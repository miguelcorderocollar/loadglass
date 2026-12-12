//! "Loadglass X is available" in the footer (issue #103, Phase 0).
//!
//! The TUI never checks on its own: it reads what the last
//! `loadglass update --check` cached, and only when the user turned checks
//! on (`loadglass update --enable-check`, or a Settings toggle in the
//! desktop app or the Omarchy plugin). A skipped version stays quiet.

use inventory_core::update;
use ratatui::text::Span;

use crate::theme::Palette;

/// Set by packagers whose package manager owns updates.
const PACKAGER_EXPLANATION: Option<&str> = option_env!("LOADGLASS_UPDATE_EXPLANATION");

/// The version to announce, read once at start. No network.
pub fn notice() -> Option<String> {
    let (_, prefs) = inventory_core::load_update_prefs(None).ok()?;
    if update::disabled_reason(prefs.check, update::disabled_by_env(), PACKAGER_EXPLANATION)
        .is_some()
    {
        return None;
    }
    let cache = update::load_cache(&update::default_cache_path()?);
    update::notice(
        cache.as_ref(),
        env!("CARGO_PKG_VERSION"),
        prefs.skip_version.as_deref(),
    )
}

/// "◒ Loadglass 0.3.0 is available · loadglass update  ·  " (compact:
/// "◒ 0.3.0 available  ·  ").
pub fn spans(version: Option<&str>, p: Palette, compact: bool) -> Vec<Span<'static>> {
    let Some(version) = version else {
        return Vec::new();
    };
    let mut spans = vec![Span::styled(
        if compact {
            format!("◒ {version} available")
        } else {
            format!("◒ Loadglass {version} is available")
        },
        p.accent(),
    )];
    if !compact {
        spans.push(Span::styled(" · ", p.muted()));
        spans.push(Span::styled("loadglass update", p.muted()));
    }
    spans.push(Span::styled("  ·  ", p.muted()));
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(spans: &[Span<'static>]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn footer_hint_only_when_a_version_is_announced() {
        let p = Palette::ansi();
        assert!(spans(None, p, false).is_empty());
        assert_eq!(
            text(&spans(Some("0.3.0"), p, false)),
            "◒ Loadglass 0.3.0 is available · loadglass update  ·  "
        );
        assert_eq!(
            text(&spans(Some("0.3.0"), p, true)),
            "◒ 0.3.0 available  ·  "
        );
    }
}
