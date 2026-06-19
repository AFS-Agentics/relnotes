mod commit;
mod config;
mod error;
mod generate;
mod git;
mod output;

use clap::{Parser, Subcommand};
use std::path::PathBuf;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ABOUT: &str = "relnotes — Automated release notes from conventional commits";

#[derive(Parser)]
#[command(name = "relnotes", version = VERSION, about = ABOUT)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Generate release notes
    Generate {
        /// Git ref to start from (e.g. v0.1.0)
        #[arg(long = "from")]
        from: Option<String>,

        /// Git ref to end at (e.g. v0.2.0, default: HEAD)
        #[arg(long = "to")]
        to: Option<String>,

        /// Show commits since a date (YYYY-MM-DD)
        #[arg(long = "since")]
        since: Option<String>,

        /// Output format: md or json
        #[arg(long = "format", default_value = None)]
        format: Option<String>,

        /// Output file path
        #[arg(short = 'o', long = "output")]
        output: Option<String>,

        /// Path to config file
        #[arg(short = 'c', long = "config")]
        config: Option<String>,

        /// Repository path (default: current directory)
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Create a relnotes.toml config file
    Init {
        /// Output path for config file
        #[arg(default_value = "relnotes.toml")]
        path: PathBuf,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Generate {
            from,
            to,
            since,
            format,
            output,
            config,
            path,
        }) => {
            let options = generate::GenerateOptions {
                from,
                to,
                since,
                format,
                output,
                config_path: config,
            };

            match generate::run_generate(&path, &options) {
                Ok(()) => {}
                Err(e) => {
                    output::print_error(&e.to_string());
                    std::process::exit(1);
                }
            }
        }
        Some(Commands::Init { path }) => {
            match init_config(&path) {
                Ok(()) => {
                    eprintln!("Created relnotes config at: {}", path.display());
                }
                Err(e) => {
                    output::print_error(&format!("Failed to create config: {e}"));
                    std::process::exit(1);
                }
            }
        }
        None => {
            // No subcommand — print help
            let _ = Cli::try_parse_from(&["relnotes", "--help"]);
        }
    }
}

fn init_config(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    if path.exists() {
        return Err(format!("Config file already exists: {}", path.display()).into());
    }
    std::fs::write(path, config::RelnotesConfig::default_toml())?;
    Ok(())
}

#[cfg(test)]
mod integration_tests {
    use std::process::Command;

    #[test]
    fn test_help_exits_zero() {
        let output = Command::new("cargo")
            .args(["run", "--", "--help"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(output.status.success());
    }

    #[test]
    fn test_version_flag() {
        let output = Command::new("cargo")
            .args(["run", "--", "--version"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(output.status.success());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("relnotes"));
    }

    #[test]
    fn test_invalid_flag_exits_nonzero() {
        let output = Command::new("cargo")
            .args(["run", "--", "--bogus"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(!output.status.success());
    }

    #[test]
    fn test_init_creates_config() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("relnotes.toml");

        let output = Command::new("cargo")
            .args(["run", "--", "init", &config_path.to_string_lossy()])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(output.status.success(), "stdout: {}, stderr: {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr));
        assert!(config_path.exists());
    }

    #[test]
    fn test_init_existing_file_fails() {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("relnotes.toml");
        std::fs::write(&config_path, "existing").unwrap();

        let output = Command::new("cargo")
            .args(["run", "--", "init", &config_path.to_string_lossy()])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(!output.status.success());
    }

    #[test]
    fn test_generate_non_git_repo_fails() {
        let dir = tempfile::tempdir().unwrap();

        let output = Command::new("cargo")
            .args(["run", "--", "generate", &dir.path().to_string_lossy()])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .expect("Failed to run cargo");
        assert!(!output.status.success());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("Error:") || stderr.contains("Not a git repository"));
    }
}
