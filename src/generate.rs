use std::path::Path;

use crate::commit::group_commits;
use crate::config::RelnotesConfig;
use crate::git::{get_commits, GitLogOptions};
use crate::output;

/// Options for the generate command.
#[derive(Debug)]
pub struct GenerateOptions {
    pub from: Option<String>,
    pub to: Option<String>,
    pub since: Option<String>,
    pub format: Option<String>,
    pub output: Option<String>,
    pub config_path: Option<String>,
}

/// Run the generate command.
pub fn run_generate(
    repo_path: &Path,
    options: &GenerateOptions,
) -> Result<(), crate::error::RelnotesError> {
    // Load config (from path or default)
    let config = load_config(options)?;

    // Git log options
    let since_date = match &options.since {
        Some(s) => {
            Some(
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map_err(|e| crate::error::RelnotesError::InvalidRange(format!(
                        "Invalid date format '{s}': {e}. Use YYYY-MM-DD."
                    )))?,
            )
        }
        None => None,
    };

    let git_options = GitLogOptions {
        from_ref: options.from.clone(),
        to_ref: options.to.clone(),
        since: since_date,
    };

    // Fetch commits
    let commits = get_commits(repo_path, &git_options, &config.tags.version_prefix)?;

    // Warn if no conventional commits found
    if commits.is_empty() {
        output::print_warning("No conventional commits found in the specified range.");
    }

    // Group commits
    let groups = group_commits(commits);

    // Determine version string for output header
    let latest_tag = find_latest_tag(repo_path, &config.tags.version_prefix).ok();
    let version: Option<&str> = options
        .to
        .as_deref()
        .or_else(|| latest_tag.as_deref());

    // Generate output
    let format = options
        .format
        .as_deref()
        .unwrap_or(&config.generate.output_format);

    // Validate format
    match format {
        "md" | "json" => {}
        _ => {
            return Err(crate::error::RelnotesError::InvalidRange(
                format!("Unknown output format: '{format}'. Supported formats: md, json"),
            ))
        }
    }

    let output_content = match format {
        "json" => output::generate_json(&groups, &config, version),
        _ => output::generate_markdown(&groups, &config, version),
    };

    // Write output
    let output_path = options
        .output
        .as_deref()
        .or(if format != "json" {
            Some(config.generate.output_file.as_str())
        } else {
            None
        });

    output::write_output(&output_content, output_path)?;

    Ok(())
}

fn load_config(options: &GenerateOptions) -> Result<RelnotesConfig, crate::error::RelnotesError> {
    match &options.config_path {
        Some(path) => RelnotesConfig::from_file(Path::new(path)),
        None => {
            // Try relnotes.toml in current directory
            let default_path = Path::new("relnotes.toml");
            if default_path.exists() {
                RelnotesConfig::from_file(default_path)
            } else {
                Ok(RelnotesConfig::default())
            }
        }
    }
}

fn find_latest_tag(repo_path: &Path, version_prefix: &str) -> Result<String, crate::error::RelnotesError> {
    let repo = git2::Repository::open(repo_path)
        .map_err(|e| crate::error::RelnotesError::NotAGitRepo(format!("{}. {e}", repo_path.display())))?;

    let pattern = format!("{}*", version_prefix);
    let tags = repo
        .tag_names(Some(&pattern))
        .map_err(crate::error::RelnotesError::GitError)?;

    // Return the last tag (alphabetically, which works for semver prefixed tags)
    tags.iter()
        .flatten()
        .last()
        .map(|s| s.to_string())
        .ok_or_else(|| {
            crate::error::RelnotesError::InvalidRange(
                "No matching tags found".to_string(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_test_repo_with_commits() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();

        let mut config = repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config.set_str("user.email", "test@test.com").unwrap();

        let sig = git2::Signature::now("test", "test@test.com").unwrap();

        // Create initial commit
        let tree_id = {
            let mut index = repo.index().unwrap();
            index.write_tree().unwrap()
        };
        let tree = repo.find_tree(tree_id).unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .unwrap();

        // Create a file and commit features
        let tree_id2 = {
            let mut index = repo.index().unwrap();
            let file_path = dir.path().join("test.txt");
            std::fs::write(&file_path, b"content").unwrap();
            index.add_path(std::path::Path::new("test.txt")).unwrap();
            index.write_tree().unwrap()
        };
        let tree2 = repo.find_tree(tree_id2).unwrap();
        let oid1 = repo
            .commit(
                Some("HEAD"),
                &sig,
                &sig,
                "feat(auth): add login\n\nBody here",
                &tree2,
                &[&repo.find_commit(
                    repo.head().unwrap().target().unwrap(),
                )
                .unwrap()],
            )
            .unwrap();

        let oid2 = repo
            .commit(
                Some("HEAD"),
                &sig,
                &sig,
                "fix(parser): fix null ptr issue",
                &tree2,
                &[&repo.find_commit(oid1).unwrap()],
            )
            .unwrap();

        // Add tag v0.1.0
        let tag_oid = repo.find_object(oid2, None).unwrap();
        repo.tag(
            "v0.1.0",
            &tag_oid,
            &sig,
            "Release v0.1.0",
            false,
        )
        .unwrap();

        dir
    }

    #[test]
    fn test_generate_in_git_repo() {
        let dir = setup_test_repo_with_commits();
        let options = GenerateOptions {
            from: None,
            to: None,
            since: None,
            format: Some("md".to_string()),
            output: None,
            config_path: None,
        };

        let result = run_generate(dir.path(), &options);
        assert!(result.is_ok());
    }

    #[test]
    fn test_generate_json_output() {
        let dir = setup_test_repo_with_commits();
        let options = GenerateOptions {
            from: None,
            to: None,
            since: None,
            format: Some("json".to_string()),
            output: None,
            config_path: None,
        };

        let result = run_generate(dir.path(), &options);
        assert!(result.is_ok());
    }

    #[test]
    fn test_generate_not_a_repo() {
        let dir = tempfile::tempdir().unwrap();
        let options = GenerateOptions {
            from: None,
            to: None,
            since: None,
            format: None,
            output: None,
            config_path: None,
        };

        let result = run_generate(dir.path(), &options);
        assert!(result.is_err());
    }
}
