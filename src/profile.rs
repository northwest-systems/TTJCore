use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io,
    path::{Path, PathBuf},
};

pub fn installed(name: &str) -> io::Result<PathBuf> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_')
    {
        return Err(io::Error::other(
            "Use lowercase letters, digits, hyphens or underscores for --profile",
        ));
    }
    let exe = std::env::current_exe()?;
    let directory = exe
        .parent()
        .ok_or_else(|| io::Error::other("Cannot locate Core installation"))?;
    Ok(directory.join("profiles").join(name))
}

pub(crate) fn absolute(home: &Path) -> io::Result<PathBuf> {
    match home.canonicalize() {
        Ok(path) => {
            #[cfg(windows)]
            if let Some(path) = path.to_str() {
                if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
                    return Ok(format!(r"\\{unc}").into());
                }
                if let Some(drive) = path.strip_prefix(r"\\?\") {
                    if drive.as_bytes().get(1) == Some(&b':') {
                        return Ok(drive.into());
                    }
                }
            }
            Ok(path)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => std::path::absolute(home),
        Err(error) => Err(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedSettings {
    sqlite_file: Option<String>,
    database_url: Option<String>,
    #[serde(default)]
    management_actors: Vec<String>,
}

pub(crate) struct Settings {
    database_url: String,
    actors: Vec<String>,
    pub saved: bool,
}

impl Settings {
    pub fn read(home: &Path, require_saved: bool) -> io::Result<Self> {
        let saved = match std::fs::read(home.join("config.json")) {
            Ok(json) => Some(
                serde_json::from_slice::<SavedSettings>(&json)
                    .map_err(|_| io::Error::other("Invalid profile config.json"))?,
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound && !require_saved => None,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Err(io::Error::other(
                    "Create config.json in the selected profile for autostart",
                ));
            }
            Err(_) => return Err(io::Error::other("Cannot read profile config.json")),
        };
        let (database_url, mut actors, saved) = match saved {
            Some(config) => {
                let url = match (config.sqlite_file, config.database_url) {
                    (None, None) => sqlite_url(home, "core.sqlite")?,
                    (Some(file), None) => sqlite_url(home, &file)?,
                    (None, Some(url))
                        if url.starts_with("postgres://") || url.starts_with("postgresql://") =>
                    {
                        url
                    }
                    _ => {
                        return Err(io::Error::other(
                            "Configure either sqlite_file or a PostgreSQL database_url",
                        ));
                    }
                };
                (url, config.management_actors, true)
            }
            None => {
                let url = match env_setting("TTJCORE_DATABASE_URL")? {
                    Some(url) => url,
                    None => sqlite_url(home, "core.sqlite")?,
                };
                let actors = match env_setting("TTJCORE_MANAGEMENT_ACTORS")? {
                    Some(value) => serde_json::from_str(&value).map_err(|_| {
                        io::Error::other("TTJCORE_MANAGEMENT_ACTORS must be a JSON string array")
                    })?,
                    None => vec![],
                };
                (url, actors, false)
            }
        };
        if actors.iter().any(|actor| actor.trim().is_empty()) {
            return Err(io::Error::other("Management principals must be non-empty"));
        }
        actors.sort_unstable();
        actors.dedup();
        Ok(Self {
            database_url,
            actors,
            saved,
        })
    }

    pub fn fingerprint(&self) -> [u8; 32] {
        let data = serde_json::to_vec(&(&self.database_url, &self.actors))
            .expect("strings serialize to JSON");
        Sha256::digest(data).into()
    }

    pub async fn connect(self, initialize: bool) -> crate::Result<crate::store::Store> {
        crate::store::Store::connect_with_actors(&self.database_url, initialize, self.actors).await
    }
}

fn env_setting(key: &str) -> io::Result<Option<String>> {
    match std::env::var(key) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(_) => Err(io::Error::other(format!("Invalid {key}"))),
    }
}

fn sqlite_url(home: &Path, file: &str) -> io::Result<String> {
    if file.is_empty()
        || file.trim_end_matches([' ', '.']) != file
        || file
            .chars()
            .any(|c| c.is_control() || "/\\:*?\"<>|".contains(c))
    {
        return Err(io::Error::other(
            "sqlite_file must be a file name within the profile",
        ));
    }
    const SQLITE_PATH: &AsciiSet = &CONTROLS.add(b'%').add(b'?').add(b'#');
    let path = home.join(file);
    let path = path
        .to_str()
        .ok_or_else(|| io::Error::other("Invalid SQLite profile path"))?;
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    Ok(format!(
        "sqlite://{}?mode=rwc",
        utf8_percent_encode(path.as_ref(), SQLITE_PATH)
    ))
}
