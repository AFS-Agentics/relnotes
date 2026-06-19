use crate::commit::CommitGroup;
use crate::config::RelnotesConfig;
use serde::Serialize;
use std::io::Write;

/// Generate markdown output for release notes.
pub fn generate_markdown(
    groups: &[CommitGroup],
    config: &RelnotesConfig,
    version: Option<&str>,
) -> String {
    let mut output = String::new();

    // Header
    output.push_str(&config.generate.header_template);
    output.push('\n');
    output.push('\n');

    // Version and date
    let version_str = version.unwrap_or("Unreleased");
    let date_str = chrono::Utc::now().format("%Y-%m-%d").to_string();
    output.push_str(&format!("## [{version_str}] - {date_str}"));
    output.push('\n');
    output.push('\n');

    // Groups
    for group in groups {
        output.push_str(&format!("### {}\n", group.heading));
        output.push('\n');
        for commit in &group.commits {
            let scope_prefix = if config.generate.include_scope {
                match &commit.scope {
                    Some(s) => format!("**{s}**: "),
                    None => String::new(),
                }
            } else {
                String::new()
            };
            output.push_str(&format!("- {scope_prefix}{}\n", commit.description));
            // Add hash as a reference
            let short_hash = &commit.hash[..7.min(commit.hash.len())];
            output.push_str(&format!("  ({short_hash})\n"));
        }
        output.push('\n');
    }

    output
}

/// JSON output structure.
#[derive(Debug, Serialize)]
pub struct JsonReleaseNotes {
    pub project: String,
    pub version: String,
    pub date: String,
    pub sections: std::collections::BTreeMap<String, Vec<JsonCommit>>,
}

#[derive(Debug, Serialize)]
pub struct JsonCommit {
    pub hash: String,
    pub r#type: String,
    pub scope: Option<String>,
    pub description: String,
    pub breaking: bool,
}

/// Generate JSON output for release notes.
pub fn generate_json(
    groups: &[CommitGroup],
    config: &RelnotesConfig,
    version: Option<&str>,
) -> String {
    let mut sections: std::collections::BTreeMap<String, Vec<JsonCommit>> =
        std::collections::BTreeMap::new();

    for group in groups {
        let commits: Vec<JsonCommit> = group
            .commits
            .iter()
            .map(|c| JsonCommit {
                hash: c.hash.clone(),
                r#type: format!("{:?}", c.commit_type).to_lowercase(),
                scope: c.scope.clone(),
                description: c.description.clone(),
                breaking: c.breaking,
            })
            .collect();
        sections.insert(group.heading.clone(), commits);
    }

    let notes = JsonReleaseNotes {
        project: config
            .project
            .name
            .clone()
            .unwrap_or_else(|| "unknown".to_string()),
        version: version
            .unwrap_or("unreleased")
            .to_string(),
        date: chrono::Utc::now().format("%Y-%m-%d").to_string(),
        sections,
    };

    serde_json::to_string_pretty(&notes).unwrap_or_else(|_| "{}".to_string())
}

/// Write output to file or stdout.
pub fn write_output(
    content: &str,
    output_file: Option<&str>,
) -> Result<(), crate::error::RelnotesError> {
    match output_file {
        Some(path) => {
            let mut file = std::fs::File::create(path)?;
            file.write_all(content.as_bytes())?;
            eprintln!("Wrote release notes to {path}");
        }
        None => {
            println!("{content}");
        }
    }
    Ok(())
}

/// Print a warning to stderr using termcolor.
pub fn print_warning(msg: &str) {
    use termcolor::{Color, ColorChoice, ColorSpec, StandardStream, WriteColor};

    let mut stderr = StandardStream::stderr(ColorChoice::Auto);
    if stderr
        .set_color(ColorSpec::new().set_fg(Some(Color::Yellow)))
        .is_ok()
    {
        let _ = write!(stderr, "Warning: ");
        let _ = stderr.reset();
    }
    let _ = writeln!(stderr, "{msg}");
}

/// Print an error to stderr using termcolor.
pub fn print_error(msg: &str) {
    use termcolor::{Color, ColorChoice, ColorSpec, StandardStream, WriteColor};

    let mut stderr = StandardStream::stderr(ColorChoice::Auto);
    if stderr
        .set_color(ColorSpec::new().set_fg(Some(Color::Red)))
        .is_ok()
    {
        let _ = write!(stderr, "Error: ");
        let _ = stderr.reset();
    }
    let _ = writeln!(stderr, "{msg}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commit::{CommitType, ConventionalCommit};

    fn make_commit(
        hash: &str,
        ct: CommitType,
        scope: Option<&str>,
        desc: &str,
        breaking: bool,
    ) -> ConventionalCommit {
        ConventionalCommit {
            hash: hash.to_string(),
            commit_type: ct,
            scope: scope.map(|s| s.to_string()),
            description: desc.to_string(),
            body: String::new(),
            breaking,
            date: None,
        }
    }

    fn make_group(heading: &str, commits: Vec<ConventionalCommit>) -> CommitGroup {
        CommitGroup {
            heading: heading.to_string(),
            commits,
        }
    }

    #[test]
    fn test_generate_markdown_format() {
        let c1 = make_commit("abc1234", CommitType::Feat, Some("auth"), "add login", false);
        let c2 = make_commit("def5678", CommitType::Fix, None, "fix crash", false);
        let group1 = make_group("Features", vec![c1]);
        let group2 = make_group("Bug Fixes", vec![c2]);
        let groups = vec![group1, group2];
        let config = RelnotesConfig::default();

        let md = generate_markdown(&groups, &config, Some("v0.1.0"));
        assert!(md.contains("## [v0.1.0] -"));
        assert!(md.contains("### Features"));
        assert!(md.contains("**auth**: add login"));
        assert!(md.contains("### Bug Fixes"));
        assert!(md.contains("fix crash"));
        assert!(md.contains("(abc1234)"));
        assert!(md.contains("(def5678)"));
    }

    #[test]
    fn test_generate_json_format() {
        let c1 = make_commit("abc1234", CommitType::Feat, Some("auth"), "add login", false);
        let group = make_group("Features", vec![c1]);
        let groups = vec![group];
        let config = RelnotesConfig::default();

        let json = generate_json(&groups, &config, Some("v0.1.0"));
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["project"], "my-project");
        assert_eq!(parsed["version"], "v0.1.0");
        assert!(parsed["sections"]["Features"].is_array());
        assert_eq!(parsed["sections"]["Features"][0]["description"], "add login");
    }

    #[test]
    fn test_generate_markdown_no_scope() {
        let c1 = make_commit("abc123", CommitType::Feat, None, "simple feature", false);
        let groups = vec![make_group("Features", vec![c1])];
        let config = RelnotesConfig::default();

        let md = generate_markdown(&groups, &config, Some("v1.0.0"));
        assert!(md.contains("- simple feature"));
        assert!(!md.contains("**:"));
    }

    #[test]
    fn test_generate_markdown_with_breaking_changes() {
        let c1 = make_commit(
            "abc999",
            CommitType::Feat,
            Some("api"),
            "breaking change",
            true,
        );
        let groups = vec![make_group("Breaking Changes", vec![c1])];
        let config = RelnotesConfig::default();

        let md = generate_markdown(&groups, &config, Some("v2.0.0"));
        assert!(md.contains("### Breaking Changes"));
        assert!(md.contains("**api**: breaking change"));
    }

    #[test]
    fn test_generate_json_empty_sections() {
        let groups = vec![];
        let config = RelnotesConfig::default();
        let json = generate_json(&groups, &config, None);
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed["sections"].as_object().map_or(true, |m| m.is_empty()));
    }
}
