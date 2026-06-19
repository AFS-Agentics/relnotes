use chrono::NaiveDate;
use std::path::Path;

use crate::commit::ConventionalCommit;
use crate::error::{RelnotesError, Result};

/// Options for fetching commits.
#[derive(Debug, Default)]
pub struct GitLogOptions {
    pub from_ref: Option<String>,
    pub to_ref: Option<String>,
    pub since: Option<NaiveDate>,
}

/// Fetch and parse conventional commits from a git repository.
pub fn get_commits(
    repo_path: &Path,
    options: &GitLogOptions,
    version_prefix: &str,
) -> Result<Vec<ConventionalCommit>> {
    let repo = git2::Repository::open(repo_path)
        .map_err(|e| RelnotesError::NotAGitRepo(format!("{}. {e}", repo_path.display())))?;

    // Determine revision range
    let range = resolve_range(&repo, options, version_prefix)?;

    // Use git2 to walk the log
    let mut revwalk = repo.revwalk().map_err(RelnotesError::GitError)?;

    if let Some((from, to)) = &range {
        // `from..to` means exclude `from`, include `to`
        revwalk.push(*to)?;
        revwalk.hide(*from)?;
    } else {
        // No range: walk all reachable commits from HEAD
        revwalk.push_head()?;
    }

    revwalk.set_sorting(git2::Sort::TIME | git2::Sort::TOPOLOGICAL)?;

    let mut commits: Vec<ConventionalCommit> = Vec::new();

    for oid_result in revwalk {
        let oid = oid_result.map_err(RelnotesError::GitError)?;
        let commit_obj = repo.find_commit(oid).map_err(RelnotesError::GitError)?;

        let hash = oid.to_string();
        let subject = commit_obj.message().unwrap_or("").to_string();

        // `subject` is the full message (subject + body). The subject line is
        // the first line.
        let first_line = subject.lines().next().unwrap_or(&subject).to_string();
        let body_only = subject
            .lines()
            .skip(1)
            .collect::<Vec<&str>>()
            .join("\n");

        let time = commit_obj.time();
        let timestamp = time.seconds();
        let naive_date = chrono::DateTime::from_timestamp(timestamp, 0).map(|dt| dt.date_naive());

        // Apply --since filter
        if let Some(since_date) = &options.since {
            if let Some(commit_date) = naive_date {
                if commit_date < *since_date {
                    continue;
                }
            }
        }

        if let Some(parsed) =
            ConventionalCommit::parse(&hash, &first_line, &body_only, naive_date)
        {
            commits.push(parsed);
        }
    }

    Ok(commits)
}

/// Resolve the git revision range.
fn resolve_range(
    repo: &git2::Repository,
    options: &GitLogOptions,
    version_prefix: &str,
) -> Result<Option<(git2::Oid, git2::Oid)>> {
    // If both from and to are given, use them directly
    if let (Some(from), Some(to)) = (&options.from_ref, &options.to_ref) {
        let from_oid = revparse_single(repo, from)?;
        let to_oid = revparse_single(repo, to)?;
        return Ok(Some((from_oid, to_oid)));
    }

    // If only from is given, use HEAD as 'to'
    if let Some(from) = &options.from_ref {
        let from_oid = revparse_single(repo, from)?;
        let head_oid = repo.head().ok().and_then(|h| h.target()).ok_or_else(|| {
            RelnotesError::InvalidRange("No HEAD reference found".to_string())
        })?;
        return Ok(Some((from_oid, head_oid)));
    }

    // If only to is given, walk backwards from to
    if let Some(to) = &options.to_ref {
        let to_oid = revparse_single(repo, to)?;
        // Find the first parent that has a conventional-commit prefix tag
        if let Some(tag_oid) = find_previous_tag(repo, &to_oid, version_prefix)? {
            return Ok(Some((tag_oid, to_oid)));
        }
        // No previous tag found — walk all commits reachable from to_oid
        let mut walk = repo.revwalk().map_err(RelnotesError::GitError)?;
        walk.push(to_oid).map_err(RelnotesError::GitError)?;
        let first_oid = match walk.last() {
            Some(Ok(oid)) => oid,
            Some(Err(e)) => return Err(RelnotesError::InvalidRange(format!("Cannot walk commits: {e}"))),
            None => return Err(RelnotesError::InvalidRange("No commits found in range".to_string())),
        };
        return Ok(Some((first_oid, to_oid)));
    }

    // No explicit range: find latest tag, or walk all if no tags
    let head = match repo.head() {
        Ok(h) => h.target().ok_or_else(|| {
            RelnotesError::InvalidRange("No HEAD reference found".to_string())
        })?,
        Err(_) => {
            return Err(RelnotesError::InvalidRange(
                "Repository has no commits".to_string(),
            ));
        }
    };

    if let Some(tag_oid) = find_previous_tag(repo, &head, version_prefix)? {
        Ok(Some((tag_oid, head)))
    } else {
        // No tags at all — walk all commits from HEAD
        Ok(None)
    }
}

/// Find the most recent tag matching `version_prefix` reachable from `oid`.
fn find_previous_tag(
    repo: &git2::Repository,
    oid: &git2::Oid,
    version_prefix: &str,
) -> Result<Option<git2::Oid>> {
    // Append * for fnmatch pattern matching (tag_names uses fnmatch)
    let pattern = format!("{}*", version_prefix);
    let tags = repo.tag_names(Some(&pattern)).map_err(RelnotesError::GitError)?;

    let mut best: Option<(git2::Oid, i32)> = None; // (oid, distance)

    for tag_name in tags.iter().flatten() {
        if let Ok(tag_obj) = repo.revparse_single(tag_name) {
            let tag_oid = tag_obj.id();
            // Check if this tag is an ancestor of `oid`
            if let Ok(merge_base) = repo.merge_base(*oid, tag_oid) {
                if merge_base == tag_oid {
                    // Count distance roughly using revwalk
                    let distance = estimate_distance(repo, &tag_oid, oid).unwrap_or(i32::MAX);
                    let is_better = match best {
                        None => true,
                        Some((_, best_dist)) => distance < best_dist,
                    };
                    if is_better {
                        best = Some((tag_oid, distance));
                    }
                }
            }
        }
    }

    Ok(best.map(|(oid, _)| oid))
}

/// Estimate commit distance between two OIDs (rough).
fn estimate_distance(
    repo: &git2::Repository,
    from: &git2::Oid,
    to: &git2::Oid,
) -> std::result::Result<i32, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.push(*to)?;
    walk.hide(*from)?;
    Ok(walk.count() as i32)
}

fn revparse_single(repo: &git2::Repository, spec: &str) -> Result<git2::Oid> {
    let obj = repo
        .revparse_single(spec)
        .map_err(|e| RelnotesError::InvalidRange(format!("Cannot resolve '{spec}': {e}")))?;
    Ok(obj.id())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: create a temporary git repo with some commits for integration testing.
    fn setup_test_repo() -> (tempfile::TempDir, git2::Repository) {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();

        // Set user config for commits
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();

        (dir, repo)
    }

    fn make_commit(repo: &git2::Repository, msg: &str) -> git2::Oid {
        let sig = git2::Signature::now("test", "test@test.com").unwrap();
        let tree_id = {
            let mut index = repo.index().unwrap();
            index.write_tree().unwrap()
        };
        let tree = repo.find_tree(tree_id).unwrap();
        let parents: Vec<git2::Commit> = repo
            .head()
            .ok()
            .and_then(|h| h.target())
            .and_then(|oid| repo.find_commit(oid).ok())
            .into_iter()
            .collect();
        let parent_refs: Vec<&git2::Commit> = parents.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, msg, &tree, &parent_refs)
            .unwrap()
    }

    #[test]
    fn test_get_commits_empty_repo() {
        let (_dir, repo) = setup_test_repo();
        let path = repo.path().parent().unwrap();
        let options = GitLogOptions::default();
        let result = get_commits(path, &options, "v");
        // Empty repo with no HEAD should error
        assert!(result.is_err());
    }

    #[test]
    fn test_get_commits_with_conventional_commits() {
        let (_dir, repo) = setup_test_repo();
        let path = repo.path().parent().unwrap().to_path_buf();

        // Make initial commit to get HEAD set up
        make_commit(&repo, "initial commit");
        make_commit(&repo, "feat(auth): add login");
        make_commit(&repo, "fix(parser): fix null ptr");
        make_commit(
            &repo,
            "feat!(api): breaking change\n\nBREAKING CHANGE: removed old API",
        );

        let options = GitLogOptions::default();
        let commits = get_commits(&path, &options, "v").unwrap();

        // Should have 3 conventional commits (skip "initial commit")
        assert_eq!(commits.len(), 3);
        // Revwalk is reverse chronological: newest commit first
        assert_eq!(commits[0].commit_type.heading(), "Features");
        assert!(commits[0].breaking); // The feat! breaking commit
        assert_eq!(commits[1].commit_type.heading(), "Bug Fixes");
        assert_eq!(commits[2].commit_type.heading(), "Features");
        assert!(!commits[2].breaking);
    }

    #[test]
    fn test_not_a_git_repo_error() {
        let dir = tempfile::tempdir().unwrap();
        let options = GitLogOptions::default();
        let result = get_commits(dir.path(), &options, "v");
        assert!(result.is_err());
        match result {
            Err(RelnotesError::NotAGitRepo(_)) => {} // expected
            _ => panic!("Expected NotAGitRepo error"),
        }
    }
}
