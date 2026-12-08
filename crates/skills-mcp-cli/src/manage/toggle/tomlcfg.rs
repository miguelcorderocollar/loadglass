//! Codex `config.toml` edits through `toml_edit`, which keeps comments,
//! ordering, and formatting of everything it does not touch. Every edit is
//! checked against the same change applied to the parsed value.

use std::path::Path;
use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TomlEdit {
    /// `[[skills.config]] path = PATH, enabled = false`: reuse an entry for
    /// the same path, or append one.
    SkillOff { path: String },
    /// Drop `[[skills.config]]` entries that turn this skill off (by any of
    /// `paths`, or by `name`), so Codex falls back to its default (on).
    SkillOn { paths: Vec<String>, name: String },
    /// `enabled = false` under `[mcp_servers.NAME]`, or remove that `false`.
    McpEnabled { name: String, enabled: bool },
}

fn same_path(a: &str, b: &str) -> bool {
    a == b || {
        let (a, b) = (Path::new(a), Path::new(b));
        matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
    }
}

pub(crate) fn apply(text: &str, edit: &TomlEdit) -> Result<String, String> {
    let before: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_owned())?;
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.message().to_owned())?;
    let mut expected = before.clone();
    match edit {
        TomlEdit::SkillOff { path } => {
            skill_off(&mut doc, path)?;
            expect_skill_off(&mut expected, path)?;
        }
        TomlEdit::SkillOn { paths, name } => {
            skill_on(&mut doc, paths, name)?;
            expect_skill_on(&mut expected, paths, name);
        }
        TomlEdit::McpEnabled { name, enabled } => {
            mcp_enabled(&mut doc, name, *enabled)?;
            expect_mcp_enabled(&mut expected, name, *enabled)?;
        }
    }
    if expected == before {
        return Ok(text.to_owned());
    }
    let edited = doc.to_string();
    let after: toml::Table = edited
        .parse()
        .map_err(|e: toml::de::Error| format!("internal error: the edit broke the file ({e})"))?;
    if after != expected {
        return Err("internal error: the edit changed more than the requested key".into());
    }
    Ok(edited)
}

fn matches_off(table: &Table, paths: &[String], name: &str) -> bool {
    let off = table.get("enabled").and_then(Item::as_bool) == Some(false);
    let by_path = table
        .get("path")
        .and_then(Item::as_str)
        .is_some_and(|p| paths.iter().any(|candidate| same_path(p, candidate)));
    let by_name = table.get("name").and_then(Item::as_str) == Some(name);
    off && (by_path || by_name)
}

fn skills_config(
    doc: &mut DocumentMut,
    create: bool,
) -> Result<Option<&mut ArrayOfTables>, String> {
    if !doc.contains_key("skills") {
        if !create {
            return Ok(None);
        }
        let mut table = Table::new();
        table.set_implicit(true);
        doc.insert("skills", Item::Table(table));
    }
    let skills = doc["skills"]
        .as_table_mut()
        .ok_or("`skills` in config.toml is not a table; edit it by hand")?;
    if !skills.contains_key("config") {
        if !create {
            return Ok(None);
        }
        skills.insert("config", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    skills["config"]
        .as_array_of_tables_mut()
        .map(Some)
        .ok_or_else(|| {
            "`skills.config` is not written as [[skills.config]] tables; edit it by hand".into()
        })
}

fn skill_off(doc: &mut DocumentMut, path: &str) -> Result<(), String> {
    let entries = skills_config(doc, true)?.expect("created");
    let index = (0..entries.len()).rev().find(|i| {
        entries
            .get(*i)
            .and_then(|table| table.get("path"))
            .and_then(Item::as_str)
            .is_some_and(|p| same_path(p, path))
    });
    match index.and_then(|i| entries.get_mut(i)) {
        Some(table) => {
            table.insert("enabled", value(false));
        }
        None => {
            let mut table = Table::new();
            table.insert("path", value(path));
            table.insert("enabled", value(false));
            entries.push(table);
        }
    }
    Ok(())
}

fn skill_on(doc: &mut DocumentMut, paths: &[String], name: &str) -> Result<(), String> {
    let Some(entries) = skills_config(doc, false)? else {
        return Ok(());
    };
    entries.retain(|table| !matches_off(table, paths, name));
    if entries.is_empty() {
        let skills = doc["skills"].as_table_mut().expect("checked above");
        skills.remove("config");
        if skills.is_empty() && skills.is_implicit() {
            doc.remove("skills");
        }
    }
    Ok(())
}

fn mcp_enabled(doc: &mut DocumentMut, name: &str, enabled: bool) -> Result<(), String> {
    let server = doc
        .get_mut("mcp_servers")
        .and_then(|servers| servers.get_mut(name))
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("`[mcp_servers.{name}]` was not found in config.toml"))?;
    if enabled {
        if server.get("enabled").and_then(Item::as_bool) == Some(false) {
            server.remove("enabled");
        }
    } else {
        server.insert("enabled", value(false));
    }
    Ok(())
}

// ------------------------------------------------------------- reference

fn expect_entries(root: &mut toml::Table) -> Option<&mut Vec<toml::Value>> {
    root.get_mut("skills")?
        .as_table_mut()?
        .get_mut("config")?
        .as_array_mut()
}

fn expect_skill_off(root: &mut toml::Table, path: &str) -> Result<(), String> {
    let skills = root
        .entry("skills")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()))
        .as_table_mut()
        .ok_or("`skills` is not a table")?;
    let entries = skills
        .entry("config")
        .or_insert_with(|| toml::Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or("`skills.config` is not a list")?;
    let existing = entries.iter_mut().rev().find(|entry| {
        entry
            .get("path")
            .and_then(toml::Value::as_str)
            .is_some_and(|p| same_path(p, path))
    });
    match existing.and_then(toml::Value::as_table_mut) {
        Some(table) => {
            table.insert("enabled".into(), toml::Value::Boolean(false));
        }
        None => {
            let mut table = toml::Table::new();
            table.insert("path".into(), toml::Value::String(path.to_owned()));
            table.insert("enabled".into(), toml::Value::Boolean(false));
            entries.push(toml::Value::Table(table));
        }
    }
    Ok(())
}

fn expect_skill_on(root: &mut toml::Table, paths: &[String], name: &str) {
    let Some(entries) = expect_entries(root) else {
        return;
    };
    entries.retain(|entry| {
        let off = entry.get("enabled").and_then(toml::Value::as_bool) == Some(false);
        let by_path = entry
            .get("path")
            .and_then(toml::Value::as_str)
            .is_some_and(|p| paths.iter().any(|candidate| same_path(p, candidate)));
        let by_name = entry.get("name").and_then(toml::Value::as_str) == Some(name);
        !(off && (by_path || by_name))
    });
    if entries.is_empty() {
        let skills = root
            .get_mut("skills")
            .and_then(toml::Value::as_table_mut)
            .expect("present");
        skills.remove("config");
        if skills.is_empty() {
            root.remove("skills");
        }
    }
}

fn expect_mcp_enabled(root: &mut toml::Table, name: &str, enabled: bool) -> Result<(), String> {
    let server = root
        .get_mut("mcp_servers")
        .and_then(|s| s.get_mut(name))
        .and_then(toml::Value::as_table_mut)
        .ok_or_else(|| format!("`[mcp_servers.{name}]` was not found in config.toml"))?;
    if enabled {
        if server.get("enabled").and_then(toml::Value::as_bool) == Some(false) {
            server.remove("enabled");
        }
    } else {
        server.insert("enabled".into(), toml::Value::Boolean(false));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_removes_a_skill_entry_keeping_comments() {
        let text =
            "# my codex config\nmodel = \"x\" # pinned\n\n[mcp_servers.docs]\ncommand = \"docs\"\n";
        let off = apply(
            text,
            &TomlEdit::SkillOff {
                path: "/s/pdf/SKILL.md".into(),
            },
        )
        .unwrap();
        assert_eq!(
            off,
            "# my codex config\nmodel = \"x\" # pinned\n\n[mcp_servers.docs]\ncommand = \"docs\"\n\n[[skills.config]]\npath = \"/s/pdf/SKILL.md\"\nenabled = false\n"
        );
        let on = apply(
            &off,
            &TomlEdit::SkillOn {
                paths: vec!["/s/pdf/SKILL.md".into()],
                name: "pdf".into(),
            },
        )
        .unwrap();
        assert_eq!(on, text);
    }

    #[test]
    fn reuses_an_existing_entry_and_removes_name_entries() {
        let text = "[[skills.config]]\npath = \"/s/pdf/SKILL.md\"\nenabled = true\n\n[[skills.config]]\nname = \"web\"\nenabled = false\n";
        let off = apply(
            text,
            &TomlEdit::SkillOff {
                path: "/s/pdf/SKILL.md".into(),
            },
        )
        .unwrap();
        assert!(
            off.starts_with("[[skills.config]]\npath = \"/s/pdf/SKILL.md\"\nenabled = false\n")
        );
        let on = apply(
            text,
            &TomlEdit::SkillOn {
                paths: vec![],
                name: "web".into(),
            },
        )
        .unwrap();
        assert_eq!(
            on,
            "[[skills.config]]\npath = \"/s/pdf/SKILL.md\"\nenabled = true\n"
        );
    }

    #[test]
    fn flips_an_mcp_server_and_refuses_missing_ones() {
        let text =
            "[mcp_servers.docs]\ncommand = \"docs\" # local\n\n[mcp_servers.docs.env]\nA = \"1\"\n";
        let off = apply(
            text,
            &TomlEdit::McpEnabled {
                name: "docs".into(),
                enabled: false,
            },
        )
        .unwrap();
        assert_eq!(
            off,
            "[mcp_servers.docs]\ncommand = \"docs\" # local\nenabled = false\n\n[mcp_servers.docs.env]\nA = \"1\"\n"
        );
        let on = apply(
            &off,
            &TomlEdit::McpEnabled {
                name: "docs".into(),
                enabled: true,
            },
        )
        .unwrap();
        assert_eq!(on, text);
        assert!(
            apply(
                text,
                &TomlEdit::McpEnabled {
                    name: "nope".into(),
                    enabled: false
                }
            )
            .is_err()
        );
        assert!(apply("model = ", &TomlEdit::SkillOff { path: "/x".into() }).is_err());
    }
}
