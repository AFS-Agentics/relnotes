use thiserror::Error;

#[derive(Error, Debug)]
pub enum RelnotesError {
    #[error("Not a git repository: {0}")]
    NotAGitRepo(String),

    #[error("Git error: {0}")]
    GitError(#[from] git2::Error),

    #[error("Config parse error at {path}:{line}:{col} — {message}")]
    ConfigParseError {
        path: String,
        line: usize,
        col: usize,
        message: String,
    },

    #[error("Config file not found: {0}")]
    ConfigNotFound(String),

    #[error("Invalid git range: {0}")]
    InvalidRange(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("TOML deserialization error: {0}")]
    TomlDeserialize(#[from] toml::de::Error),

    #[error("JSON serialization error: {0}")]
    JsonSerialize(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, RelnotesError>;
