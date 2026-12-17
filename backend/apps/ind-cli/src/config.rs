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

/// Whether an API key sent to this address crosses a network unencrypted. Plain HTTP to
/// the same machine never leaves it, which is how a local instance is normally reached.
pub fn sends_key_in_the_clear(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    let host = match authority.strip_prefix('[') {
        Some(bracketed) => bracketed.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    };
    !(host == "localhost"
        || host.ends_with(".localhost")
        || host == "::1"
        || host.starts_with("127."))
}

/// The address in use, for commands that work without a key. The environment wins over
/// what `ind login` remembered, so a script can point one run at another instance.
fn chosen_url(
    from_environment: Option<String>,
    remembered: impl FnOnce() -> Result<Option<String>>,
) -> Result<Option<String>> {
    match from_environment {
        Some(url) => normalize_url(&url).map(Some),
        None => remembered(),
    }
}

pub fn url() -> Result<Option<String>> {
    chosen_url(variable(URL_VARIABLE), remembered_url)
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
            .map_err(|error| missing_key(&url, &error))?,
    };
    Ok(Target { url, key })
}

/// Where a host has no keychain service at all, as on most servers, `ind login` cannot
/// store a key either, so only the variable is worth suggesting.
fn missing_key(url: &str, error: &keyring::Error) -> anyhow::Error {
    match error {
        keyring::Error::NoDefaultStore => {
            anyhow!(
                "no API key for {url}: this system has no keychain to keep one in; set {KEY_VARIABLE}"
            )
        }
        _ => anyhow!("no API key for {url} ({error}); run `ind login {url}` or set {KEY_VARIABLE}"),
    }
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
    use super::{chosen_url, missing_key, normalize_url, sends_key_in_the_clear};

    #[test]
    fn the_environment_wins_over_the_remembered_address() {
        let remembered = || Ok(Some("https://remembered.example.com".to_owned()));
        assert_eq!(
            chosen_url(Some("https://other.example.com/mcp".into()), remembered)
                .ok()
                .flatten()
                .as_deref(),
            Some("https://other.example.com")
        );
        assert_eq!(
            chosen_url(None, remembered).ok().flatten().as_deref(),
            Some("https://remembered.example.com")
        );
        assert!(chosen_url(Some("not an address".into()), remembered).is_err());
    }

    #[test]
    fn without_a_keychain_only_the_variable_is_suggested() {
        let url = "https://read.example.com";
        let headless = missing_key(url, &keyring::Error::NoDefaultStore).to_string();
        assert!(headless.contains("set IND_API_KEY"), "{headless}");
        assert!(!headless.contains("ind login"), "{headless}");

        let not_stored = missing_key(url, &keyring::Error::NoEntry).to_string();
        assert!(
            not_stored.contains(&format!("run `ind login {url}`")),
            "{not_stored}"
        );
        assert!(not_stored.contains("set IND_API_KEY"), "{not_stored}");
    }

    #[test]
    fn only_plain_http_to_another_machine_exposes_the_key() {
        for exposed in ["http://read.example.com", "http://192.168.1.20:3000/x"] {
            assert!(sends_key_in_the_clear(exposed), "{exposed}");
        }
        for safe in [
            "https://read.example.com",
            "http://localhost:3000",
            "http://indelible.localhost",
            "http://127.0.0.1:38473",
            "http://[::1]:3000",
        ] {
            assert!(!sends_key_in_the_clear(safe), "{safe}");
        }
    }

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
