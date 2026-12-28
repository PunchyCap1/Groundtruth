//! Lab partner settings: which provider and model to use (a small JSON file in the
//! user's config folder) and API keys (the operating system's credential store).
//!
//! Keys never go in the settings file, the repository or circuit files:
//! - macOS: Keychain
//! - Windows: Credential Manager
//! - Linux: Secret Service (GNOME Keyring, KWallet)
//!
//! A key in `.env` (e.g. `GEMINI_API_KEY`) still works as a developer fallback.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A model vendor the lab partner can use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    #[default]
    Gemini,
    Claude,
    /// Any OpenAI-compatible server: Ollama, LM Studio, llama.cpp, ...
    Local,
}

/// Claude models offered in the picker. The first is the default.
pub const CLAUDE_MODELS: [&str; 3] = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"];

impl ProviderKind {
    pub const ALL: [ProviderKind; 3] = [ProviderKind::Gemini, ProviderKind::Claude, ProviderKind::Local];

    pub fn name(self) -> &'static str {
        match self {
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Claude => "Claude",
            ProviderKind::Local => "Local model",
        }
    }

    /// A shorter name for tight spots, like the lab partner panel header.
    pub fn short_name(self) -> &'static str {
        match self {
            ProviderKind::Local => "Local",
            k => k.name(),
        }
    }

    /// Models offered in the picker; the first is the default. Local models come from the server instead.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            ProviderKind::Gemini => &crate::GEMINI_MODELS,
            ProviderKind::Claude => &CLAUDE_MODELS,
            ProviderKind::Local => &[],
        }
    }

    /// False when a key is optional (local servers).
    pub fn needs_key(self) -> bool {
        self != ProviderKind::Local
    }

    /// The `.env` variable that can hold this provider's key.
    pub fn env_var(self) -> &'static str {
        match self {
            ProviderKind::Gemini => "GEMINI_API_KEY",
            ProviderKind::Claude => "ANTHROPIC_API_KEY",
            ProviderKind::Local => "LOCAL_MODEL_API_KEY",
        }
    }

    /// Where to get a key (or the model server), for the settings window.
    pub fn key_help(self) -> (&'static str, &'static str) {
        match self {
            ProviderKind::Gemini => ("https://aistudio.google.com/apikey", "Get a free key from Google AI Studio"),
            ProviderKind::Claude => ("https://platform.claude.com/keys/api-keys", "Create a key in the Claude Console (pay per use)"),
            ProviderKind::Local => ("https://ollama.com/download", "Get Ollama to run models on this computer (free)"),
        }
    }

    /// The account name the key is stored under in the credential store.
    fn keychain_user(self) -> &'static str {
        match self {
            ProviderKind::Gemini => "gemini-api-key",
            ProviderKind::Claude => "claude-api-key",
            ProviderKind::Local => "local-model-api-key",
        }
    }
}

/// Saved between runs in `settings.json`. Unknown or missing fields fall back to defaults,
/// so older and newer versions of the app can share the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub provider: ProviderKind,
    /// The chosen model for each provider, so switching back keeps the choice.
    pub models: BTreeMap<ProviderKind, String>,
    /// Base URL of the local model server, ending in `/v1`.
    pub local_url: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self { provider: ProviderKind::default(), models: BTreeMap::new(), local_url: crate::assistant::local::DEFAULT_URL.into() }
    }
}

impl Settings {
    /// `~/Library/Application Support/Groundtruth/settings.json` on macOS,
    /// `%APPDATA%\Groundtruth\config\settings.json` on Windows, `~/.config/groundtruth/settings.json` on Linux.
    pub fn default_path() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "Groundtruth").map(|d| d.config_dir().join("settings.json"))
    }

    /// Reads the file, or returns defaults if it is missing or unreadable.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?).with_context(|| format!("writing {}", path.display()))
    }

    /// The model for `kind`: the saved choice, else `env_default` (e.g. `GEMINI_MODEL`), else the
    /// first offered. Empty for a local server until a model is picked.
    pub fn model(&self, kind: ProviderKind, env_default: Option<&str>) -> String {
        self.models
            .get(&kind)
            .map(String::as_str)
            .or(env_default)
            .or(kind.models().first().copied())
            .unwrap_or_default()
            .to_string()
    }
}

/// Where the active key came from, shown in the settings window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySource {
    Keychain,
    Env,
}

/// The key to use: one saved in the credential store wins over one in `.env`.
pub fn resolve_key(stored: Option<String>, env: Option<String>) -> Option<(String, KeySource)> {
    let clean = |k: Option<String>| k.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    clean(stored).map(|k| (k, KeySource::Keychain)).or_else(|| clean(env).map(|k| (k, KeySource::Env)))
}

/// What the operating system calls its credential store, for labels.
pub fn store_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS Keychain"
    } else if cfg!(windows) {
        "Windows Credential Manager"
    } else {
        "system keyring"
    }
}

const KEYCHAIN_SERVICE: &str = "Groundtruth";

fn entry(kind: ProviderKind) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYCHAIN_SERVICE, kind.keychain_user()).map_err(|e| match (e, keyring::Entry::store_status()) {
        // The store failed to start (e.g. no Secret Service on a bare Linux box): say why.
        (keyring::Error::NoDefaultStore, Err(why)) => anyhow::anyhow!("the {} isn't available ({why})", store_name()),
        (e, _) => anyhow::Error::new(e).context("opening the credential store"),
    })
}

/// The key saved in the credential store, if any. Errors mean the store itself failed
/// (e.g. no keyring service on Linux), not that no key was saved.
pub fn load_key(kind: ProviderKind) -> Result<Option<String>> {
    match entry(kind)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e).context("reading the key from the credential store"),
    }
}

pub fn save_key(kind: ProviderKind, key: &str) -> Result<()> {
    entry(kind)?.set_password(key.trim()).context("saving the key to the credential store")
}

pub fn delete_key(kind: ProviderKind) -> Result<()> {
    match entry(kind)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e).context("removing the key from the credential store"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_tolerate_old_files() {
        let dir = std::env::temp_dir().join(format!("groundtruth-settings-{}", std::process::id()));
        let path = dir.join("nested").join("settings.json");
        assert_eq!(Settings::load(&path), Settings::default(), "missing file gives defaults");

        let mut s = Settings::default();
        s.models.insert(ProviderKind::Gemini, "gemini-3.1-pro-preview".into());
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path), s);
        assert!(!std::fs::read_to_string(&path).unwrap().to_lowercase().contains("key"), "no keys in the settings file");

        std::fs::write(&path, r#"{"provider": "claude", "someday": true}"#).unwrap();
        let old = Settings::load(&path);
        assert_eq!(old.provider, ProviderKind::Claude, "unknown fields are ignored");
        assert_eq!(old.local_url, crate::assistant::local::DEFAULT_URL, "missing fields get defaults");
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default(), "a broken file gives defaults");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn model_falls_back_to_env_then_first_offered() {
        let mut s = Settings::default();
        let g = ProviderKind::Gemini;
        assert_eq!(s.model(g, None), crate::GEMINI_MODELS[0]);
        assert_eq!(s.model(g, Some("gemini-x")), "gemini-x");
        s.models.insert(g, "gemini-y".into());
        assert_eq!(s.model(g, Some("gemini-x")), "gemini-y");
        assert_eq!(s.model(ProviderKind::Claude, None), CLAUDE_MODELS[0]);
        assert_eq!(s.model(ProviderKind::Local, None), "", "local models come from the server");
    }

    /// Writes, reads and removes a key in the real credential store. Ignored by default because
    /// it needs one; CI runs it on macOS and Windows: `cargo test keychain_round_trip -- --ignored`
    #[test]
    #[ignore]
    fn keychain_round_trip() {
        let kind = ProviderKind::Gemini;
        let before = load_key(kind).unwrap();
        save_key(kind, " test-key-123 ").unwrap();
        assert_eq!(load_key(kind).unwrap().as_deref(), Some("test-key-123"), "saved trimmed");
        delete_key(kind).unwrap();
        assert_eq!(load_key(kind).unwrap(), None);
        delete_key(kind).unwrap(); // removing twice is fine
        if let Some(k) = before {
            save_key(kind, &k).unwrap();
        }
    }

    #[test]
    fn keychain_key_wins_over_env() {
        assert_eq!(resolve_key(Some("a".into()), Some("b".into())), Some(("a".into(), KeySource::Keychain)));
        assert_eq!(resolve_key(None, Some(" b ".into())), Some(("b".into(), KeySource::Env)));
        assert_eq!(resolve_key(Some("  ".into()), None), None);
        assert_eq!(resolve_key(None, None), None);
    }
}
