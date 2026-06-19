use serde::{Deserialize, Serialize};

/// Project configuration block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    pub name: Option<String>,
    pub version: Option<String>,
    pub repository: Option<String>,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            name: Some("my-project".to_string()),
            version: Some("0.1.0".to_string()),
            repository: None,
        }
    }
}

/// Generation settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateConfig {
    #[serde(default = "default_output_format")]
    pub output_format: String,
    #[serde(default = "default_output_file")]
    pub output_file: String,
    #[serde(default = "default_header_template")]
    pub header_template: String,
    #[serde(default = "default_true")]
    pub include_scope: bool,
    #[serde(default = "default_true")]
    pub group_by_type: bool,
}

fn default_output_format() -> String {
    "md".to_string()
}
fn default_output_file() -> String {
    "CHANGELOG.md".to_string()
}
fn default_header_template() -> String {
    "# Changelog".to_string()
}
fn default_true() -> bool {
    true
}

impl Default for GenerateConfig {
    fn default() -> Self {
        Self {
            output_format: default_output_format(),
            output_file: default_output_file(),
            header_template: default_header_template(),
            include_scope: true,
            group_by_type: true,
        }
    }
}

/// Tag / version settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagsConfig {
    #[serde(default = "default_version_prefix")]
    pub version_prefix: String,
    #[serde(default = "default_true")]
    pub include_unreleased: bool,
}

fn default_version_prefix() -> String {
    "v".to_string()
}

impl Default for TagsConfig {
    fn default() -> Self {
        Self {
            version_prefix: default_version_prefix(),
            include_unreleased: true,
        }
    }
}

/// Top-level relnotes.toml config.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelnotesConfig {
    #[serde(default)]
    pub project: ProjectConfig,
    #[serde(default)]
    pub generate: GenerateConfig,
    #[serde(default)]
    pub tags: TagsConfig,
}

impl Default for RelnotesConfig {
    fn default() -> Self {
        Self {
            project: ProjectConfig::default(),
            generate: GenerateConfig::default(),
            tags: TagsConfig::default(),
        }
    }
}

impl RelnotesConfig {
    /// Load from a TOML file path.
    pub fn from_file(path: &std::path::Path) -> Result<Self, crate::error::RelnotesError> {
        if !path.exists() {
            return Err(crate::error::RelnotesError::ConfigNotFound(
                path.display().to_string(),
            ));
        }
        let content = std::fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Return the default config serialized as TOML.
    pub fn default_toml() -> String {
        use std::fmt::Write;
        let mut s = String::new();
        writeln!(s, "[project]").ok();
        writeln!(s, r#"name = "my-project""#).ok();
        writeln!(s, r#"version = "0.1.0""#).ok();
        writeln!(s, r#"# repository = "https://github.com/user/repo""#).ok();
        writeln!(s).ok();
        writeln!(s, "[generate]").ok();
        writeln!(s, r#"output_format = "md""#).ok();
        writeln!(s, r#"output_file = "CHANGELOG.md""#).ok();
        writeln!(s, "header_template = \"# Changelog\"").ok();
        writeln!(s, "include_scope = true").ok();
        writeln!(s, "group_by_type = true").ok();
        writeln!(s).ok();
        writeln!(s, "[tags]").ok();
        writeln!(s, r#"version_prefix = "v""#).ok();
        writeln!(s, "include_unreleased = true").ok();
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config_roundtrip() {
        let config = RelnotesConfig::default();
        let toml_str = toml::to_string(&config).unwrap();
        let parsed: RelnotesConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.project.name, Some("my-project".to_string()));
        assert_eq!(parsed.generate.output_format, "md");
        assert!(parsed.tags.include_unreleased);
    }

    #[test]
    fn test_default_toml_parses() {
        let toml_str = RelnotesConfig::default_toml();
        let parsed: RelnotesConfig = toml::from_str(&toml_str).unwrap();
        assert_eq!(parsed.project.name, Some("my-project".to_string()));
        assert_eq!(parsed.generate.output_file, "CHANGELOG.md");
    }

    #[test]
    fn test_minimal_config_defaults() {
        let minimal = r#"
[project]
name = "test"
"#;
        let parsed: RelnotesConfig = toml::from_str(minimal).unwrap();
        assert_eq!(parsed.project.name, Some("test".to_string()));
        assert_eq!(parsed.generate.output_format, "md");
        assert_eq!(parsed.tags.version_prefix, "v");
    }
}
