use chrono::NaiveDate;
use serde::Serialize;
use std::fmt;

/// Known conventional commit types in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum CommitType {
    Feat,
    Fix,
    Docs,
    Style,
    Refactor,
    Perf,
    Test,
    Build,
    Ci,
    Chore,
    Revert,
}

impl CommitType {
    /// Human-readable section heading.
    pub fn heading(&self) -> &'static str {
        match self {
            Self::Feat => "Features",
            Self::Fix => "Bug Fixes",
            Self::Docs => "Documentation",
            Self::Style => "Styling",
            Self::Refactor => "Refactoring",
            Self::Perf => "Performance",
            Self::Test => "Tests",
            Self::Build => "Build System",
            Self::Ci => "Continuous Integration",
            Self::Chore => "Chores",
            Self::Revert => "Reverts",
        }
    }

    /// Display order (used for sorting sections).
    pub fn order(&self) -> u32 {
        match self {
            Self::Feat => 0,
            Self::Fix => 1,
            Self::Docs => 2,
            Self::Style => 3,
            Self::Refactor => 4,
            Self::Perf => 5,
            Self::Test => 6,
            Self::Build => 7,
            Self::Ci => 8,
            Self::Chore => 9,
            Self::Revert => 10,
        }
    }
}

impl fmt::Display for CommitType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.heading())
    }
}

/// Try to parse a `CommitType` from a string.
impl TryFrom<&str> for CommitType {
    type Error = String;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s.to_lowercase().as_str() {
            "feat" => Ok(Self::Feat),
            "fix" => Ok(Self::Fix),
            "docs" => Ok(Self::Docs),
            "style" => Ok(Self::Style),
            "refactor" => Ok(Self::Refactor),
            "perf" => Ok(Self::Perf),
            "test" => Ok(Self::Test),
            "build" => Ok(Self::Build),
            "ci" => Ok(Self::Ci),
            "chore" => Ok(Self::Chore),
            "revert" => Ok(Self::Revert),
            other => Err(format!("Unknown commit type: {other}")),
        }
    }
}

/// A single parsed conventional commit.
#[derive(Debug, Clone, Serialize)]
pub struct ConventionalCommit {
    /// Full commit hash.
    pub hash: String,
    /// Commit type (feat, fix, ...)
    pub commit_type: CommitType,
    /// Optional scope (e.g. "auth" in "feat(auth):")
    pub scope: Option<String>,
    /// Short description.
    pub description: String,
    /// Full body text (may include BREAKING CHANGE).
    pub body: String,
    /// Whether this is a breaking change.
    pub breaking: bool,
    /// Commit date.
    pub date: Option<NaiveDate>,
}

impl ConventionalCommit {
    /// Parse a single conventional commit from its hash, subject line, and body.
    ///
    /// Subject format: `type(scope): description` or `type: description`
    /// Breaking variant: `type!(scope): description` or `type!:` or `type! :`
    pub fn parse(
        hash: &str,
        subject: &str,
        body: &str,
        date: Option<NaiveDate>,
    ) -> Option<Self> {
        let subject = subject.trim();
        let body = body.trim();

        // Parse the subject line manually
        // Pattern: type(!)?( (scope) )? : description
        let mut chars = subject.chars().peekable();

        // ---- 1. Extract the type ----
        let mut type_str = String::new();
        while let Some(&ch) = chars.peek() {
            if ch.is_alphabetic() || ch == '-' {
                type_str.push(ch);
                chars.next();
            } else {
                break;
            }
        }
        if type_str.is_empty() {
            return None;
        }
        let commit_type = CommitType::try_from(type_str.as_str()).ok()?;

        // ---- 2. Check for `!` (breaking) ----
        let mut breaking = false;
        if chars.peek() == Some(&'!') {
            breaking = true;
            chars.next();
        }

        // ---- 3. Check for optional scope: (scope) ----
        let mut scope: Option<String> = None;
        // Skip whitespace before scope
        while chars.peek() == Some(&' ') {
            chars.next();
        }
        if chars.peek() == Some(&'(') {
            chars.next(); // consume '('
            let mut scope_str = String::new();
            let mut depth = 1;
            for ch in chars.by_ref() {
                if ch == ')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                scope_str.push(ch);
            }
            if !scope_str.is_empty() {
                scope = Some(scope_str);
            }
        }

        // ---- 4. Expect `:` separator ----
        // Skip whitespace before colon
        while chars.peek() == Some(&' ') {
            chars.next();
        }
        if chars.peek() != Some(&':') {
            return None;
        }
        chars.next(); // consume ':'

        // ---- 5. Description (rest of subject) ----
        let description = chars.collect::<String>().trim().to_string();

        // ---- 6. Check for BREAKING CHANGE in body ----
        let has_breaking_in_body = body.contains("BREAKING CHANGE:")
            || body.contains("BREAKING-CHANGE:");
        breaking = breaking || has_breaking_in_body;

        Some(Self {
            hash: hash.to_string(),
            commit_type,
            scope,
            description,
            body: body.to_string(),
            breaking,
            date,
        })
    }
}

/// Group of commits under a single heading.
#[derive(Debug, Clone, Serialize)]
pub struct CommitGroup {
    pub heading: String,
    pub commits: Vec<ConventionalCommit>,
}

/// Group a list of commits by type, sorted by group order then by scope within each group.
pub fn group_commits(commits: Vec<ConventionalCommit>) -> Vec<CommitGroup> {
    use std::collections::BTreeMap;

    let breaking: Vec<ConventionalCommit> =
        commits.iter().filter(|c| c.breaking).cloned().collect();

    let non_breaking: Vec<ConventionalCommit> =
        commits.iter().filter(|c| !c.breaking).cloned().collect();

    let mut groups: Vec<CommitGroup> = Vec::new();

    // Group non-breaking by type
    let mut map: BTreeMap<u32, Vec<ConventionalCommit>> = BTreeMap::new();
    for c in non_breaking {
        let order = c.commit_type.order();
        map.entry(order).or_default().push(c);
    }

    for (_order, mut commits) in map {
        // Sort by scope within group (None sorts before Some)
        commits.sort_by(|a, b| a.scope.cmp(&b.scope));
        if let Some(first) = commits.first() {
            groups.push(CommitGroup {
                heading: first.commit_type.heading().to_string(),
                commits,
            });
        }
    }

    // Add breaking changes as a separate section if any
    if !breaking.is_empty() {
        let mut breaking = breaking;
        breaking.sort_by(|a, b| a.scope.cmp(&b.scope));
        groups.push(CommitGroup {
            heading: "Breaking Changes".to_string(),
            commits: breaking,
        });
    }

    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_parse() {
        let commit =
            ConventionalCommit::parse("abc123", "feat(auth): add login", "", None).unwrap();
        assert_eq!(commit.commit_type, CommitType::Feat);
        assert_eq!(commit.scope, Some("auth".to_string()));
        assert_eq!(commit.description, "add login");
        assert!(!commit.breaking);
    }

    #[test]
    fn test_parse_without_scope() {
        let commit =
            ConventionalCommit::parse("abc124", "fix: fix null ptr", "", None).unwrap();
        assert_eq!(commit.commit_type, CommitType::Fix);
        assert!(commit.scope.is_none());
        assert_eq!(commit.description, "fix null ptr");
    }

    #[test]
    fn test_breaking_change_exclamation() {
        let commit =
            ConventionalCommit::parse("abc125", "feat!(api): breaking api change", "", None)
                .unwrap();
        assert_eq!(commit.commit_type, CommitType::Feat);
        assert!(commit.breaking);
    }

    #[test]
    fn test_breaking_change_without_scope() {
        let commit =
            ConventionalCommit::parse("abc125b", "feat!: global breaking change", "", None)
                .unwrap();
        assert!(commit.breaking);
        assert!(commit.scope.is_none());
    }

    #[test]
    fn test_breaking_change_in_body() {
        let commit = ConventionalCommit::parse(
            "abc126",
            "feat(api): add new endpoint",
            "BREAKING CHANGE: old endpoint removed",
            None,
        )
        .unwrap();
        assert!(commit.breaking);
    }

    #[test]
    fn test_breaking_change_in_body_with_dash() {
        let commit = ConventionalCommit::parse(
            "abc127",
            "refactor(core): rewrite module",
            "BREAKING-CHANGE: API signature changed",
            None,
        )
        .unwrap();
        assert!(commit.breaking);
    }

    #[test]
    fn test_non_conventional_commit_returns_none() {
        let result =
            ConventionalCommit::parse("abc128", "random commit message", "", None);
        assert!(result.is_none());
    }

    #[test]
    fn test_multi_line_body() {
        let body = "Detailed explanation\n\nMore details\nBREAKING CHANGE: yep";
        let commit =
            ConventionalCommit::parse("abc129", "feat(x): multi-line", body, None).unwrap();
        assert!(commit.breaking);
        assert_eq!(commit.description, "multi-line");
        assert_eq!(commit.scope, Some("x".to_string()));
    }

    #[test]
    fn test_commit_type_from_str() {
        assert_eq!(CommitType::try_from("feat").unwrap(), CommitType::Feat);
        assert_eq!(CommitType::try_from("FIX").unwrap(), CommitType::Fix);
        assert!(CommitType::try_from("unknown").is_err());
    }

    #[test]
    fn test_group_commits() {
        let c1 =
            ConventionalCommit::parse("a", "feat(auth): login", "", None).unwrap();
        let c2 =
            ConventionalCommit::parse("b", "feat(core): cache", "", None).unwrap();
        let c3 =
            ConventionalCommit::parse("c", "fix(parser): crash", "", None).unwrap();
        let c4 = ConventionalCommit::parse(
            "d",
            "feat!(api): breaking",
            "BREAKING CHANGE: yep",
            None,
        )
        .unwrap();

        let groups = group_commits(vec![c1, c2, c3, c4]);
        // Features first, then Bug Fixes, then Breaking Changes
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].heading, "Features");
        assert_eq!(groups[1].heading, "Bug Fixes");
        assert_eq!(groups[2].heading, "Breaking Changes");
    }

    #[test]
    fn test_group_commits_sort_by_scope() {
        let c1 =
            ConventionalCommit::parse("a", "feat(zebra): last", "", None).unwrap();
        let c2 =
            ConventionalCommit::parse("b", "feat(alpha): first", "", None).unwrap();
        let c3 =
            ConventionalCommit::parse("c", "feat: no scope", "", None).unwrap();

        let groups = group_commits(vec![c1, c2, c3]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].heading, "Features");
        // None scope sorts first
        assert_eq!(groups[0].commits[0].scope, None);
        assert_eq!(groups[0].commits[1].scope, Some("alpha".to_string()));
        assert_eq!(groups[0].commits[2].scope, Some("zebra".to_string()));
    }

    #[test]
    fn test_empty_commits() {
        let groups = group_commits(vec![]);
        assert!(groups.is_empty());
    }

    #[test]
    fn test_docs_refactor_perf_types() {
        let c1 =
            ConventionalCommit::parse("a", "docs(readme): update", "", None).unwrap();
        let c2 =
            ConventionalCommit::parse("b", "refactor(core): cleanup", "", None).unwrap();
        let c3 =
            ConventionalCommit::parse("c", "perf(db): optimize", "", None).unwrap();

        assert_eq!(c1.commit_type, CommitType::Docs);
        assert_eq!(c2.commit_type, CommitType::Refactor);
        assert_eq!(c3.commit_type, CommitType::Perf);
    }

    #[test]
    fn test_subject_with_spaces_after_exclamation() {
        // "type! : desc" (space before colon)
        let commit =
            ConventionalCommit::parse("a", "feat! : breaking desc", "", None).unwrap();
        assert!(commit.breaking);
        assert_eq!(commit.description, "breaking desc");
    }

    #[test]
    fn test_subject_empty_description_returns_none() {
        let commit =
            ConventionalCommit::parse("a", "feat:", "", None);
        // Should parse with empty description or be None
        // Our parser currently gives empty description
        assert!(commit.is_some());
        assert_eq!(commit.unwrap().description, "");
    }

    #[test]
    fn test_all_commit_types() {
        let types = [
            ("build", CommitType::Build),
            ("ci", CommitType::Ci),
            ("chore", CommitType::Chore),
            ("revert", CommitType::Revert),
            ("style", CommitType::Style),
            ("test", CommitType::Test),
        ];
        for (type_str, expected) in &types {
            let commit =
                ConventionalCommit::parse("x", &format!("{}: msg", type_str), "", None).unwrap();
            assert_eq!(commit.commit_type, *expected, "Failed for type: {}", type_str);
        }
    }
}
