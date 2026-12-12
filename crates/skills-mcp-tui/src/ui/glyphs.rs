//! Small glyph and mark helpers shared by the list and inspector.

use super::*;

pub(super) fn kind_glyph(kind: &str) -> &'static str {
    match kind {
        "marketplace" => "▦",
        "source" => "⌂",
        "client" => "●",
        "workspace" => "▰",
        _ => "·",
    }
}

/// Stable two-letter client monograms: terminals cannot rely on inline image
/// protocols, and letters survive SSH, tmux, and `NO_COLOR`. Agents use the
/// fixed, unique marks of the shared agent list; anything else gets the
/// initials of its label.
pub(super) fn client_mark(client: &str) -> String {
    let value = client.trim().to_ascii_lowercase();
    if value == "shared" || value == "shared / neutral" {
        return "SH".into();
    }
    if let Some(agent) = inventory_core::agent_for_name(&value) {
        return agent.mark.into();
    }
    // Initials of the human label: "Gemini CLI" → GC, "Windsurf" → WI.
    let label = client_label(client);
    let words = label
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>();
    let mark = match words.as_slice() {
        [] => "??".to_owned(),
        [one] => one.chars().take(2).collect(),
        [first, second, ..] => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
    };
    mark.to_ascii_uppercase()
}
