//! What the user chooses (`config.toml`) and what has to survive a restart (`state.json`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::lang::Lang;
use crate::system::Limits;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// `en`, `es` or `auto`.
    pub language: Language,
    pub focus: Lengths,
    pub panel: Panel,
    pub web: Web,
    pub connect: Connect,
    /// From where on the panel warns.
    pub limits: Limits,
    pub weather: Option<Place>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Language(pub String);

/// Minutes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Lengths {
    pub work: u32,
    pub rest: u32,
    pub long_rest: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    /// Keep the screen on while plugged in.
    pub keep_awake: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Web {
    /// Whether other devices can reach the panel.
    pub enabled: bool,
    pub port: u16,
    /// Whoever has it can see and change everything.
    pub key: String,
}

/// Where `qtask connect` sends the state of this machine.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Connect {
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl Default for Language {
    fn default() -> Self {
        Self("auto".to_owned())
    }
}

impl Default for Lengths {
    fn default() -> Self {
        Self {
            work: 25,
            rest: 5,
            long_rest: 15,
        }
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self { keep_awake: true }
    }
}

impl Default for Web {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 7979,
            key: String::new(),
        }
    }
}

impl Config {
    fn path() -> Result<PathBuf> {
        let folder = dirs::config_dir().context("no user configuration folder found")?;
        Ok(folder.join("qtask").join("config.toml"))
    }

    pub fn load() -> Result<Self> {
        let path = Self::path()?;
        match fs::read_to_string(&path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("mistake in {}", path.display()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    /// The same, with a key for the web page.
    pub fn load_with_key() -> Result<Self> {
        let mut config = Self::load()?;
        if config.web.key.is_empty() {
            config.web.key = new_key()?;
            config.save()?;
        }
        Ok(config)
    }

    pub fn save(&self) -> Result<()> {
        write_private(&Self::path()?, &toml::to_string_pretty(self)?)
    }

    pub fn lang(&self) -> Lang {
        Lang::new(&self.language.0)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub note: String,
    /// The day of the rounds below.
    pub day: Option<NaiveDate>,
    pub rounds: u32,
}

impl Saved {
    fn path() -> Result<PathBuf> {
        let folder = dirs::state_dir()
            .or_else(dirs::data_local_dir)
            .context("no user state folder found")?;
        Ok(folder.join("qtask").join("state.json"))
    }

    pub fn load() -> Self {
        Self::path()
            .ok()
            .and_then(|path| fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        write_private(&Self::path()?, &serde_json::to_string_pretty(self)?)
    }
}

/// Replaces the file in one step, readable only by its owner: it can hold the key.
pub fn write_private(path: &Path, text: &str) -> Result<()> {
    let folder = path.parent().context("a file needs a folder")?;
    fs::create_dir_all(folder)?;
    let temporary = path.with_extension("tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(&temporary)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temporary, path))
        .with_context(|| format!("cannot save {}", path.display()))
}

/// Eight characters that are easy to copy by eye: no 0/o or 1/l.
fn new_key() -> Result<String> {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).context("cannot create a key")?;
    Ok(bytes
        .iter()
        .map(|byte| LETTERS[usize::from(byte & 31)] as char)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_file_keeps_the_other_defaults() {
        let config: Config = toml::from_str("[focus]\nwork = 50\n[limits]\ncpu = 80.0").unwrap();
        assert_eq!((config.focus.work, config.focus.rest), (50, 5));
        assert_eq!((config.limits.cpu, config.limits.disk), (80.0, 92.0));
        assert_eq!(config.web.port, 7979);
        let whole = toml::to_string_pretty(&config).unwrap();
        assert!(toml::from_str::<Config>(&whole).is_ok(), "{whole}");
    }

    #[test]
    fn keys_are_long_and_different() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(a.len(), 8);
        assert_ne!(a, b);
    }
}
