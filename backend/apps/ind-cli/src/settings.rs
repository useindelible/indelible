//! Where the instance address and its API key are remembered: the address in a small
//! file, the key in the operating system's keychain. `IND_URL` and `IND_API_KEY` win over
//! both, which is how a script or a CI job supplies them.

use std::path::PathBuf;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

const KEYCHAIN_SERVICE: &str = "indelible-cli";
const URL_VARIABLE: &str = "IND_URL";
const KEY_VARIABLE: &str = "IND_API_KEY";

pub struct Target {
    pub url: String,
    pub key: String,
}

#[derive(Serialize, Deserialize)]
struct Remembered {
    url: String,
}

fn variable(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn file() -> Result<PathBuf> {
    let directory = dirs::config_dir().ok_or_else(|| anyhow!("no configuration directory"))?;
    Ok(directory.join("ind").join("config.json"))
}

fn remembered_url() -> Result<Option<String>> {
    let path = file()?;
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let remembered: Remembered = serde_json::from_str(&text)
                .with_context(|| format!("{} is not valid", path.display()))?;
            Ok(Some(remembered.url))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("could not read {}", path.display())),
    }
}

/// An instance address in one spelling: scheme and host, no trailing slash, and without
/// the `/mcp` a person may have copied from the Developer page.
pub fn normalize_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_suffix("/mcp").unwrap_or(trimmed);
    let rest = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"));
    match rest {
        Some(host) if !host.is_empty() => Ok(trimmed.to_owned()),
        _ => bail!("{raw} is not an address; give one like https://read.example.com"),
    }
}

/// The address in use, for commands that work without a key.
pub fn url() -> Result<Option<String>> {
    match variable(URL_VARIABLE) {
        Some(url) => normalize_url(&url).map(Some),
        None => remembered_url(),
    }
}

pub fn key_from_environment() -> Option<String> {
    variable(KEY_VARIABLE)
}

pub fn resolve() -> Result<Target> {
    let url = url()?.ok_or_else(|| {
        anyhow!("no instance to talk to; run `ind login <url>` or set {URL_VARIABLE}")
    })?;
    let key = match key_from_environment() {
        Some(key) => key,
        None => keyring::Entry::new(KEYCHAIN_SERVICE, &url)
            .and_then(|entry| entry.get_password())
            .map_err(|error| {
                anyhow!(
                    "no API key for {url} ({error}); run `ind login {url}` or set {KEY_VARIABLE}"
                )
            })?,
    };
    Ok(Target { url, key })
}

pub fn remember(target: &Target) -> Result<()> {
    keyring::Entry::new(KEYCHAIN_SERVICE, &target.url)
        .and_then(|entry| entry.set_password(&target.key))
        .map_err(|error| {
            anyhow!(
                "could not store the key in the system keychain ({error}); \
                 set {URL_VARIABLE} and {KEY_VARIABLE} instead"
            )
        })?;
    let path = file()?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)
            .with_context(|| format!("could not create {}", directory.display()))?;
    }
    let text = serde_json::to_string_pretty(&Remembered {
        url: target.url.clone(),
    })?;
    std::fs::write(&path, text).with_context(|| format!("could not write {}", path.display()))
}

/// Returns the address that was forgotten, if one was remembered.
pub fn forget() -> Result<Option<String>> {
    let Some(url) = remembered_url()? else {
        return Ok(None);
    };
    match keyring::Entry::new(KEYCHAIN_SERVICE, &url).and_then(|entry| entry.delete_credential()) {
        Ok(()) | Err(keyring::Error::NoEntry) => {}
        Err(error) => bail!("could not remove the key from the system keychain ({error})"),
    }
    let path = file()?;
    std::fs::remove_file(&path).with_context(|| format!("could not remove {}", path.display()))?;
    Ok(Some(url))
}

#[cfg(test)]
mod tests {
    use super::normalize_url;

    #[test]
    fn an_address_is_kept_in_one_spelling() {
        for (raw, expected) in [
            ("https://read.example.com", "https://read.example.com"),
            (" https://read.example.com/ ", "https://read.example.com"),
            ("https://read.example.com/mcp", "https://read.example.com"),
            ("https://read.example.com/mcp/", "https://read.example.com"),
            ("http://localhost:38473", "http://localhost:38473"),
            (
                "https://example.com/indelible",
                "https://example.com/indelible",
            ),
        ] {
            assert_eq!(normalize_url(raw).ok().as_deref(), Some(expected), "{raw}");
        }
        for raw in ["read.example.com", "ftp://read.example.com", "https://", ""] {
            assert!(normalize_url(raw).is_err(), "{raw}");
        }
    }
}
