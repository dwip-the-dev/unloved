//! Runtime configuration schema and TOML parser for Unloved.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned when loading or validating configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read configuration file {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to parse TOML configuration: {0}")]
    Parse(#[from] toml::de::Error),
}

/// Top-level Unloved runtime configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnlovedConfig {
    pub runtime: RuntimeConfig,
    pub filesystem: FilesystemConfig,
    pub networking: NetworkingConfig,
    pub graphics: GraphicsConfig,
}

impl UnlovedConfig {
    /// Parses configuration from a TOML string.
    pub fn from_toml_str(contents: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(contents)?)
    }

    /// Loads configuration from a TOML file on disk.
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref();
        let contents = std::fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_toml_str(&contents)
    }
}

/// General runtime settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuntimeConfig {
    pub verbose: bool,
    pub preferred_architecture: Option<String>,
}

/// Explicit filesystem access boundaries for guest applications.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilesystemConfig {
    /// Optional virtualized root directory for guest path resolution.
    pub sandbox_root: Option<PathBuf>,
    /// Whether guest paths may read from the user's host home directory.
    pub allow_host_home: bool,
    /// Explicit host directories permitted to guest applications.
    pub allowed_paths: Vec<PathBuf>,
}

/// Configurable networking policy for guest applications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkingConfig {
    pub enabled: bool,
    pub allow_local_discovery: bool,
    pub allowed_ports: Vec<u16>,
}

impl Default for NetworkingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_local_discovery: true,
            allowed_ports: Vec::new(),
        }
    }
}

/// Preferred Linux display backend selection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreferredGraphicsBackend {
    #[default]
    Auto,
    Wayland,
    X11,
}

/// Graphics and windowing configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GraphicsConfig {
    pub preferred_backend: PreferredGraphicsBackend,
    pub high_dpi: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_and_custom_toml() {
        let cfg = UnlovedConfig::from_toml_str("").expect("empty TOML should parse to defaults");
        assert!(!cfg.filesystem.allow_host_home);
        assert!(cfg.networking.enabled);

        let custom = r#"
            [runtime]
            verbose = true
            preferred_architecture = "x86_64"

            [filesystem]
            allow_host_home = false
            allowed_paths = ["/tmp/unloved-share"]

            [networking]
            enabled = true
            allow_local_discovery = true
            allowed_ports = [53317]

            [graphics]
            preferred_backend = "wayland"
            high_dpi = true
        "#;
        let parsed = UnlovedConfig::from_toml_str(custom).expect("custom TOML should parse");
        assert!(parsed.runtime.verbose);
        assert_eq!(
            parsed.runtime.preferred_architecture.as_deref(),
            Some("x86_64")
        );
        assert_eq!(parsed.networking.allowed_ports, vec![53317]);
        assert_eq!(
            parsed.graphics.preferred_backend,
            PreferredGraphicsBackend::Wayland
        );
        assert!(parsed.graphics.high_dpi);
    }
}
