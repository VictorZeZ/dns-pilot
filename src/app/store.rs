//! The two provider lists. The app's own list is compiled into the program, so
//! every update replaces it and nobody can edit it. The user's entries live in
//! their own file beside the app, which updates never touch.
use crate::domain::{Kind, Provider, Settings};
use serde::Deserialize;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const PERSONAL: &str = "my-dns.json";
const SETTINGS: &str = "settings.json";
/// Earlier versions kept both lists together in this file.
const LEGACY: &str = "dns-list.json";
const BUILTIN: &str = include_str!("../../assets/dns-list.json");

pub struct Store {
    /// Built-in entries followed by the user's.
    pub providers: Vec<Provider>,
    /// Why saving is disabled: an unreadable file must never be overwritten.
    pub error: Option<String>,
}

#[derive(Deserialize)]
struct LegacyEntry {
    #[serde(flatten)]
    provider: Provider,
    #[serde(default)]
    builtin: bool,
}

fn folder() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.parent().unwrap_or(Path::new(".")).to_owned())
}

/// Saves the user's entries; built-in ones are never written out.
pub fn save(providers: &[Provider]) -> Result<(), String> {
    folder()
        .and_then(|dir| save_in(&dir, providers))
        .map_err(|e| format!("Could not save {PERSONAL}: {e}"))
}

/// Writes through a temporary file so a crash cannot leave half a list.
fn save_in(dir: &Path, providers: &[Provider]) -> std::io::Result<()> {
    let own: Vec<&Provider> = providers.iter().filter(|p| p.kind == Kind::Own).collect();
    write(dir, PERSONAL, &own)
}

fn write<T: serde::Serialize>(dir: &Path, file: &str, value: &T) -> std::io::Result<()> {
    let temp = dir.join(file).with_extension("tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(value)?)?;
    std::fs::rename(temp, dir.join(file))
}

/// Preferences are easy to set again, so a bad file only means defaults.
pub fn load_settings() -> Settings {
    let stored = folder()
        .map_err(|e| format!("Could not locate {SETTINGS}: {e}"))
        .and_then(|dir| read(&dir, SETTINGS));
    stored
        .unwrap_or_else(|e| {
            crate::journal::add(format!("Error: {e}"));
            None
        })
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    folder()
        .and_then(|dir| write(&dir, SETTINGS, settings))
        .map_err(|e| format!("Could not save {SETTINGS}: {e}"))
}

/// None when the file does not exist.
fn read<T: serde::de::DeserializeOwned>(dir: &Path, file: &str) -> Result<Option<T>, String> {
    let text = match std::fs::read_to_string(dir.join(file)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Could not read {file}: {e}")),
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{file} is damaged: {e}"))
}

/// Moves the user's entries out of the old combined file, once. The old file is
/// removed only after they are safely stored.
fn migrate(dir: &Path) -> Result<Vec<Provider>, String> {
    let Some(entries) = read::<Vec<LegacyEntry>>(dir, LEGACY)? else {
        return Ok(Vec::new());
    };
    let own: Vec<Provider> = entries
        .into_iter()
        .filter(|e| !e.builtin)
        .map(|e| e.provider)
        .collect();
    if !own.is_empty() {
        save_in(dir, &own).map_err(|e| format!("Could not save {PERSONAL}: {e}"))?;
    }
    // Failing to delete is harmless: the personal file now takes priority.
    let _ = std::fs::remove_file(dir.join(LEGACY));
    Ok(own)
}

fn personal(dir: &Path) -> Result<Vec<Provider>, String> {
    match read(dir, PERSONAL)? {
        Some(own) => Ok(own),
        None => migrate(dir),
    }
}

fn builtin() -> Vec<Provider> {
    // The embedded list is checked by a test, so it cannot fail in a release.
    let mut list: Vec<Provider> = serde_json::from_str(BUILTIN).unwrap_or_default();
    for provider in &mut list {
        provider.kind = Kind::Builtin;
    }
    list
}

pub fn load() -> Store {
    let mut providers = builtin();
    let own = folder()
        .map_err(|e| format!("Could not locate {PERSONAL}: {e}"))
        .and_then(|dir| personal(&dir));
    let error = match own {
        Ok(own) => {
            providers.extend(own);
            None
        }
        Err(error) => Some(error),
    };
    Store { providers, error }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::FamilyChoice;

    fn temp_folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("dns-pilot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn builtin_list_is_valid() {
        let list: Vec<Provider> = serde_json::from_str(BUILTIN).unwrap();
        let mut names = std::collections::HashSet::new();
        for p in &list {
            assert!(names.insert(p.name.to_lowercase()), "duplicate {}", p.name);
            assert!(p.effective(FamilyChoice::V4).is_some());
            let parsed =
                p.addresses(FamilyChoice::V4).count() + p.addresses(FamilyChoice::V6).count();
            assert_eq!(parsed, p.ipv4.len() + p.ipv6.len(), "{}", p.name);
        }
    }

    #[test]
    fn migrates_only_the_users_entries() {
        let dir = temp_folder("migrate");
        let old = r#"[{"name":"Google","ipv4":["8.8.8.8"],"builtin":true},
                      {"name":"Mine","ipv4":["10.0.0.1"],"builtin":false}]"#;
        std::fs::write(dir.join(LEGACY), old).unwrap();
        let names = |list: Vec<Provider>| list.into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(personal(&dir).unwrap()), ["Mine"]);
        assert!(!dir.join(LEGACY).exists());
        assert_eq!(names(personal(&dir).unwrap()), ["Mine"]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn saving_leaves_builtin_entries_out() {
        let dir = temp_folder("save");
        save_in(&dir, &builtin()).unwrap();
        assert_eq!(
            read::<Vec<Provider>>(&dir, PERSONAL).unwrap(),
            Some(Vec::new())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_reported_and_kept() {
        let dir = temp_folder("damaged");
        std::fs::write(dir.join(PERSONAL), "not json").unwrap();
        assert!(personal(&dir).is_err());
        assert!(dir.join(PERSONAL).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
