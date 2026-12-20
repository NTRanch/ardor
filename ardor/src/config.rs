//! The XDG config file layer (Owner ruling 2026-12-15: every
//! estate server reads a real config file).
//!
//! File: `$XDG_CONFIG_HOME/ardor/ardor.toml`, falling back to
//! `~/.config/ardor/ardor.toml` when `XDG_CONFIG_HOME` is unset
//! or empty. A missing file is the compiled defaults — no new
//! error. A present file that does not parse is an error the
//! binary refuses on at startup.
//!
//! Precedence, per setting: explicit flag / environment >
//! config file > compiled-in default. The file carries the
//! server home, the Blender binary, and the python3 binary —
//! the three settings that used to be env/flag-only.

use std::path::PathBuf;
use std::sync::OnceLock;

use serde::Deserialize;

/// The file's settings. Every field is optional; an absent
/// field falls through to the compiled default.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// Server home (under `--home` and `$ARDOR_HOME`).
    pub home: Option<String>,
    /// Blender binary (under an explicit tool argument and
    /// `$ARDOR_BLENDER`, above the official-build cache).
    pub blender: Option<String>,
    /// python3 binary (under `$ARDOR_PYTHON3`).
    pub python3: Option<String>,
}

/// The config file's path: `$XDG_CONFIG_HOME/ardor/ardor.toml`,
/// else `~/.config/ardor/ardor.toml`. `None` when neither
/// variable yields a home.
pub fn config_path() -> Option<PathBuf> {
    config_path_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        std::env::var_os("HOME"),
    )
}

fn config_path_from(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let base = match xdg {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(home?).join(".config"),
    };
    Some(base.join("ardor").join("ardor.toml"))
}

/// Load the config file. A missing file is the defaults; a
/// malformed one is an error naming the file.
pub fn load() -> Result<FileConfig, String> {
    let Some(path) = config_path() else {
        return Ok(FileConfig::default());
    };
    if !path.is_file() {
        return Ok(FileConfig::default());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("ardor config {}: {e}", path.display()))?;
    toml::from_str(&text)
        .map_err(|e| format!("ardor config {}: {e}", path.display()))
}

/// The process-wide cached file config. The binary validates
/// with [`load`] at startup before this is ever consulted; a
/// load failure here (a library consumer that skipped the
/// startup check) degrades to the defaults with a warning,
/// never a panic.
pub fn cached() -> &'static FileConfig {
    static CACHE: OnceLock<FileConfig> = OnceLock::new();
    CACHE.get_or_init(|| match load() {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("ardor: {e}; using compiled defaults");
            FileConfig::default()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_prefers_xdg_config_home() {
        assert_eq!(
            config_path_from(Some("/tmp/xdg".into()), Some("/home/op".into())),
            Some(PathBuf::from("/tmp/xdg/ardor/ardor.toml"))
        );
    }

    #[test]
    fn path_falls_back_to_home_config() {
        assert_eq!(
            config_path_from(None, Some("/home/op".into())),
            Some(PathBuf::from("/home/op/.config/ardor/ardor.toml"))
        );
        assert_eq!(
            config_path_from(Some("".into()), Some("/home/op".into())),
            Some(PathBuf::from("/home/op/.config/ardor/ardor.toml"))
        );
    }

    #[test]
    fn path_no_home_is_none() {
        assert_eq!(config_path_from(None, None), None);
    }

    #[test]
    fn file_parses_and_rejects_unknown_keys() {
        let cfg: FileConfig =
            toml::from_str("home = \"/srv/ardor\"\npython3 = \"python3.12\"\n")
                .expect("parse");
        assert_eq!(cfg.home.as_deref(), Some("/srv/ardor"));
        assert_eq!(cfg.python3.as_deref(), Some("python3.12"));
        assert!(cfg.blender.is_none());
        assert!(toml::from_str::<FileConfig>("bogus = 1").is_err());
    }
}
