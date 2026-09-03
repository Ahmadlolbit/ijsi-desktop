//! Typed engine errors. Front-ends (CLI, Tauri) convert these to their own surfaces.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("io error: {0}")]
    IoPlain(#[from] std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("could not parse TOML: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("could not serialize TOML: {0}")]
    TomlSer(#[from] toml::ser::Error),

    #[error("git error: {0}")]
    Git(String),

    #[error("process `{cmd}` failed: {message}")]
    Process { cmd: String, message: String },

    #[error("could not determine the home directory")]
    NoHomeDir,

    #[error("{0}")]
    Busy(String),

    #[error("{0}")]
    Other(String),
}

/// Convenience result type used throughout the engine.
pub type Result<T> = std::result::Result<T, CoreError>;

impl CoreError {
    /// Wrap an io error with the path that produced it.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        CoreError::Io {
            path: path.into(),
            source,
        }
    }
}
