//! The provider list on disk, beside the app in an administrator-only folder.
use crate::domain::{Provider, merge};
use std::io::ErrorKind;
use std::path::PathBuf;

const FILE: &str = "dns-list.json";
const BUILTIN: &str = include_str!("../../assets/dns-list.json");

pub struct Store {
    pub providers: Vec<Provider>,
    /// Why saving is disabled: an unreadable file must never be overwritten.
    pub error: Option<String>,
}

fn path() -> std::io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(FILE))
}

/// Writes through a temporary file so a crash cannot leave half a list.
pub fn save(providers: &[Provider]) -> Result<(), String> {
    let write = || -> std::io::Result<()> {
        let path = path()?;
        let temp = path.with_extension("tmp");
        std::fs::write(&temp, serde_json::to_vec_pretty(providers)?)?;
        std::fs::rename(temp, path)
    };
    write().map_err(|e| format!("Could not save {FILE}: {e}"))
}

fn saved() -> Result<Vec<Provider>, String> {
    let text = match path().and_then(std::fs::read_to_string) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Could not read {FILE}: {e}")),
    };
    serde_json::from_str(&text).map_err(|e| format!("{FILE} is damaged: {e}"))
}

/// Loads the list and brings the file up to date with this version's built-ins.
pub fn load() -> Store {
    // The embedded list is checked by a test, so it cannot fail in a release.
    let builtin: Vec<Provider> = serde_json::from_str(BUILTIN).unwrap_or_default();
    match saved() {
        Ok(saved) => {
            let providers = merge(builtin, saved.clone());
            let error = (providers != saved)
                .then(|| save(&providers).err())
                .flatten();
            Store { providers, error }
        }
        Err(error) => Store {
            providers: builtin,
            error: Some(error),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::FamilyChoice;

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
}
