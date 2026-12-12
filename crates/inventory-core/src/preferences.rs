//! The user's Loadglass preferences (ADR-021), shared by every surface.
//!
//! One small TOML file, `$XDG_CONFIG_HOME/loadglass/config.toml`
//! (`~/.config/loadglass/config.toml`), overridable with `LOADGLASS_CONFIG`.
//! This module owns its format. The CLI (`loadglass agents`) and Rust
//! surfaces that link the core call it; the Omarchy plugin and the TUI go
//! through the CLI. Hiding an agent anywhere hides it everywhere.

use crate::model::{Diagnostic, InventorySnapshot};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const HIDDEN_KEY: &str = "hidden_clients";
/// `[update]`: the opt-in new-version check (issue #103).
const UPDATE_TABLE: &str = "update";

/// The home folder `--home` scoped this process to, if any.
static SCOPED_HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Read and write the preference under `home` (`--home`) for the rest of
/// this process, so a sandbox scan never applies or changes the real
/// hidden-agents preference. `LOADGLASS_CONFIG` still wins: it names the
/// file explicitly. The first call wins.
pub fn scope_preferences_to_home(home: &Path) {
    // Relative to where we started, like the scan's own `--home`.
    let home = match std::env::current_dir() {
        Ok(cwd) if home.is_relative() => cwd.join(home),
        _ => home.to_path_buf(),
    };
    let _ = SCOPED_HOME.set(home);
}

/// Where the config lives. `LOADGLASS_CONFIG` wins, then `XDG_CONFIG_HOME`,
/// then `~/.config`. Under [`scope_preferences_to_home`], `XDG_CONFIG_HOME`
/// counts only when it is inside that home.
pub fn preferences_path() -> Result<PathBuf, String> {
    preferences_path_in(None)
}

/// [`preferences_path`], but with `home` (the `--home` of `loadglass
/// update`) the file is always `<home>/.config/loadglass/config.toml`, even
/// when `LOADGLASS_CONFIG` is set: a sandbox never writes the real config.
pub fn preferences_path_in(home: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(home) = home {
        return Ok(home.join(".config").join("loadglass").join("config.toml"));
    }
    if let Some(path) = std::env::var_os("LOADGLASS_CONFIG").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute());
    if let Some(home) = SCOPED_HOME.get() {
        let base = xdg
            .filter(|path| path.starts_with(home))
            .unwrap_or_else(|| home.join(".config"));
        return Ok(base.join("loadglass").join("config.toml"));
    }
    let base = xdg
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .ok_or(
            "cannot find the config directory: set HOME, XDG_CONFIG_HOME, or LOADGLASS_CONFIG",
        )?;
    Ok(base.join("loadglass").join("config.toml"))
}

fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(toml::Table::new()),
        Err(error) => return Err(format!("could not read {}: {error}", path.display())),
    };
    text.parse::<toml::Table>().map_err(|error| {
        format!(
            "{} is not valid TOML ({}). Fix or delete it",
            path.display(),
            error.message().trim()
        )
    })
}

fn hidden_from(table: &toml::Table, path: &Path) -> Result<BTreeSet<String>, String> {
    let Some(value) = table.get(HIDDEN_KEY) else {
        return Ok(BTreeSet::new());
    };
    let invalid = || {
        format!(
            "`{HIDDEN_KEY}` in {} must be a list of agent ids, such as [\"cursor\"]. Fix it, or run `loadglass agents unhide --all`",
            path.display()
        )
    };
    value
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|item| {
            item.as_str()
                .map(|id| id.trim().to_ascii_lowercase())
                .ok_or_else(invalid)
        })
        .filter(|id| id.as_ref().map_or(true, |id| !id.is_empty()))
        .collect()
}

/// The agents the user hid, and the file they came from. A missing file
/// means nothing is hidden.
pub fn load_hidden_clients() -> Result<(PathBuf, BTreeSet<String>), String> {
    let path = preferences_path()?;
    let table = read_table(&path)?;
    let hidden = hidden_from(&table, &path)?;
    Ok((path, hidden))
}

/// Save the hidden agents, keeping every other key in the file.
pub fn save_hidden_clients(path: &Path, hidden: &BTreeSet<String>) -> Result<(), String> {
    let mut table = read_table(path)?;
    if hidden.is_empty() {
        table.remove(HIDDEN_KEY);
    } else {
        table.insert(
            HIDDEN_KEY.into(),
            toml::Value::Array(hidden.iter().cloned().map(toml::Value::String).collect()),
        );
    }
    write_table(path, &table)
}

/// The new-version check preferences (`[update]`). Off unless the user
/// turned it on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpdatePrefs {
    /// `check = true`: look for a new version at most once a day.
    pub check: bool,
    /// `skip_version = "0.3.0"`: do not mention this version again.
    pub skip_version: Option<String>,
}

fn update_from(table: &toml::Table, path: &Path) -> Result<UpdatePrefs, String> {
    let Some(value) = table.get(UPDATE_TABLE) else {
        return Ok(UpdatePrefs::default());
    };
    let invalid = |what: &str| {
        format!(
            "`{UPDATE_TABLE}` in {} {what}. Fix it, or run `loadglass update --disable-check`",
            path.display()
        )
    };
    let update = value
        .as_table()
        .ok_or_else(|| invalid("must be a table such as [update]"))?;
    let check = match update.get("check") {
        None => false,
        Some(value) => value
            .as_bool()
            .ok_or_else(|| invalid("has `check` that is not true or false"))?,
    };
    let skip_version = match update.get("skip_version") {
        None => None,
        Some(value) => Some(
            value
                .as_str()
                .ok_or_else(|| invalid("has `skip_version` that is not a string"))?
                .trim()
                .to_owned(),
        )
        .filter(|v| !v.is_empty()),
    };
    Ok(UpdatePrefs {
        check,
        skip_version,
    })
}

/// The update-check preferences and the file they came from (`home`: see
/// [`preferences_path_in`]). A missing file means the check is off.
pub fn load_update_prefs(home: Option<&Path>) -> Result<(PathBuf, UpdatePrefs), String> {
    let path = preferences_path_in(home)?;
    let table = read_table(&path)?;
    let prefs = update_from(&table, &path)?;
    Ok((path, prefs))
}

/// Save the update-check preferences, keeping every other key in the file.
pub fn save_update_prefs(home: Option<&Path>, prefs: &UpdatePrefs) -> Result<PathBuf, String> {
    let path = preferences_path_in(home)?;
    let mut table = read_table(&path)?;
    let mut update = toml::Table::new();
    if prefs.check {
        update.insert("check".into(), toml::Value::Boolean(true));
    }
    if let Some(version) = &prefs.skip_version {
        update.insert("skip_version".into(), toml::Value::String(version.clone()));
    }
    if update.is_empty() {
        table.remove(UPDATE_TABLE);
    } else {
        table.insert(UPDATE_TABLE.into(), toml::Value::Table(update));
    }
    write_table(&path, &table)?;
    Ok(path)
}

fn write_table(path: &Path, table: &toml::Table) -> Result<(), String> {
    let mut text = String::from(
        "# Loadglass preferences. Edit with `loadglass agents hide|unhide` and `loadglass update`.\n",
    );
    text.push_str(&toml::to_string(table).map_err(|e| e.to_string())?);
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| format!("could not create {}: {e}", parent.display()))?;
    let temp = parent.join(format!(".config.toml.tmp-{}", std::process::id()));
    fs::write(&temp, text).map_err(|e| format!("could not write {}: {e}", temp.display()))?;
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        format!("could not save {}: {e}", path.display())
    })
}

/// Hide or show `ids` and save. Returns the file and the new hidden set.
/// Hiding an id that is not a known agent is refused, so a typo is never
/// saved; showing one is allowed, to clean up a hand-edited file.
pub fn set_clients_hidden(
    ids: &[String],
    hide: bool,
) -> Result<(PathBuf, BTreeSet<String>), String> {
    let (path, mut hidden) = load_hidden_clients()?;
    for id in ids {
        let id = id.trim().to_ascii_lowercase();
        if hide && !crate::is_known_agent(&id) {
            return Err(format!(
                "unknown agent `{id}`. Run `loadglass agents` to list agent ids"
            ));
        }
        if hide {
            hidden.insert(id);
        } else {
            hidden.remove(&id);
        }
    }
    save_hidden_clients(&path, &hidden)?;
    Ok((path, hidden))
}

/// Show every agent again. Returns the file.
pub fn show_all_clients() -> Result<PathBuf, String> {
    let path = preferences_path()?;
    save_hidden_clients(&path, &BTreeSet::new())?;
    Ok(path)
}

/// Apply the saved hidden-agents preference to a snapshot about to be shown.
///
/// Agents in `keep` (named explicitly, such as `--client` or `--for`) are
/// never hidden. A config that cannot be read hides nothing and becomes a
/// warning diagnostic, so a typo never blanks the inventory.
pub fn apply_hidden_preference(snapshot: &mut InventorySnapshot, keep: &[&str]) {
    let mut hidden = match load_hidden_clients() {
        Ok((_, hidden)) => hidden,
        Err(message) => {
            let path = preferences_path()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            if !snapshot.diagnostics.iter().any(|d| d.code == "config") {
                snapshot.diagnostics.push(Diagnostic {
                    id: "diagnostic-loadglass-config".into(),
                    severity: "warning".into(),
                    code: "config".into(),
                    client: None,
                    message: format!("Hidden agents were not applied: {message}"),
                    path,
                    recovery: Some(
                        "Fix the file, or run `loadglass agents unhide --all` to reset it.".into(),
                    ),
                });
                snapshot.scan.status = "partial".into();
            }
            return;
        }
    };
    for client in keep {
        hidden.remove(&client.to_ascii_lowercase());
    }
    crate::hide_clients(snapshot, &hidden);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_list_parses_lowercases_and_rejects_bad_shapes() {
        let path = Path::new("/x/config.toml");
        let table: toml::Table = "hidden_clients = [\"Cursor\", \"zed\", \"\"]"
            .parse()
            .unwrap();
        let hidden = hidden_from(&table, path).unwrap();
        assert_eq!(hidden.into_iter().collect::<Vec<_>>(), ["cursor", "zed"]);
        let table: toml::Table = "hidden_clients = \"cursor\"".parse().unwrap();
        assert!(
            hidden_from(&table, path)
                .unwrap_err()
                .contains("list of agent ids")
        );
        let table: toml::Table = "other = 1".parse().unwrap();
        assert!(hidden_from(&table, path).unwrap().is_empty());
    }

    #[test]
    fn save_keeps_other_keys() {
        let dir = std::env::temp_dir().join(format!("loadglass-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("loadglass/config.toml");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "future_key = true\n").unwrap();
        let hidden: BTreeSet<String> = ["zed".to_owned(), "cursor".to_owned()].into();
        save_hidden_clients(&path, &hidden).unwrap();
        let table = read_table(&path).unwrap();
        assert_eq!(table.get("future_key"), Some(&toml::Value::Boolean(true)));
        assert_eq!(hidden_from(&table, &path).unwrap(), hidden);
        save_hidden_clients(&path, &BTreeSet::new()).unwrap();
        assert!(
            !fs::read_to_string(&path)
                .unwrap()
                .contains("hidden_clients")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn update_prefs_default_off_and_round_trip_beside_hidden_agents() {
        let dir = std::env::temp_dir().join(format!("loadglass-upd-prefs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        // `--home` puts the file inside that home.
        // `--home` wins over LOADGLASS_CONFIG: a sandbox stays a sandbox.
        let path = preferences_path_in(Some(&dir)).unwrap();
        assert_eq!(path, dir.join(".config/loadglass/config.toml"));
        let (_, prefs) = load_update_prefs(Some(&dir)).unwrap();
        assert_eq!(prefs, UpdatePrefs::default());
        let hidden: BTreeSet<String> = ["zed".to_owned()].into();
        save_hidden_clients(&path, &hidden).unwrap();
        let prefs = UpdatePrefs {
            check: true,
            skip_version: Some("0.3.0".into()),
        };
        save_update_prefs(Some(&dir), &prefs).unwrap();
        assert_eq!(load_update_prefs(Some(&dir)).unwrap().1, prefs);
        assert_eq!(
            hidden_from(&read_table(&path).unwrap(), &path).unwrap(),
            hidden
        );
        save_update_prefs(Some(&dir), &UpdatePrefs::default()).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("[update]"));
        let table: toml::Table = "update = 1".parse().unwrap();
        assert!(update_from(&table, &path).is_err());
        let table: toml::Table = "[update]\ncheck = \"yes\"".parse().unwrap();
        assert!(update_from(&table, &path).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
