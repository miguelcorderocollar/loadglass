//! Small shared pieces: tooltips, key hints that show only when Settings →
//! Keyboard → "Show keyboard hints" is on, state badges, agent icons and
//! skeleton bars.

use super::{InventoryApp, keycap, r};
use crate::i18n::tf;
use crate::logos;
use crate::model::client_label;
use crate::theme::Theme;
use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, Hsla, IntoElement, SharedString, Window,
    div, img, prelude::*, pulsating_between,
};
use std::time::Duration;

/// A hover tooltip: a small panel with one line of text.
pub struct Tip {
    text: SharedString,
    theme: Theme,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let th = self.theme;
        div()
            .px(r(8.))
            .py(r(4.))
            .rounded(th.round(2.))
            .bg(th.panel)
            .border_1()
            .border_color(th.fg(0.22))
            .shadow_md()
            .font_family(th.ui)
            .text_size(r(12.))
            .text_color(th.foreground)
            .child(self.text.clone())
    }
}

/// The builder `.tooltip()` takes, for a fixed text.
pub fn tip(
    text: impl Into<SharedString>,
    theme: Theme,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView + 'static {
    let text = text.into();
    move |_, cx| {
        let text = text.clone();
        cx.new(|_| Tip { text, theme }).into()
    }
}

/// How a badge reads: green ✓, muted ✕, amber ⚠, or plain muted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Off,
    Warn,
    Bad,
    Muted,
    /// An update is available: accent ↑.
    Update,
}

/// A subtle pill: tinted fill, its glyph, then the text.
pub fn badge(th: &Theme, tone: Tone, text: impl Into<SharedString>) -> gpui::Div {
    let (color, glyph) = match tone {
        Tone::Good => (th.ok, "✓"),
        Tone::Off => (th.fg(0.55), "✕"),
        Tone::Warn => (th.warning, "⚠"),
        Tone::Bad => (th.urgent, "!"),
        Tone::Muted => (th.fg(0.55), ""),
        Tone::Update => (th.accent, "↑"),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(r(4.))
        .px(r(7.))
        .h(r(20.))
        .rounded_full()
        .bg(Hsla {
            a: if matches!(tone, Tone::Off | Tone::Muted) {
                0.10
            } else {
                0.14
            },
            ..color
        })
        .text_size(r(11.5))
        .text_color(if matches!(tone, Tone::Off | Tone::Muted) {
            th.fg(0.7)
        } else {
            color
        })
        .when(!glyph.is_empty(), |d| {
            d.child(div().text_color(color).child(glyph))
        })
        .child(text.into())
}

/// An agent's name for a tooltip: Claude Desktop says it is the app.
pub fn agent_name(client: &str) -> String {
    let label = client_label(client);
    if client == "claude-desktop" {
        tf("desktop.agent.app", &[&label])
    } else {
        label
    }
}

/// A placeholder bar for loading states; pulses with [`shimmer`].
pub fn skeleton_bar(th: &Theme, width: gpui::DefiniteLength, height: f32) -> gpui::Div {
    div()
        .w(width)
        .h(r(height))
        .flex_none()
        .rounded(th.round(3.))
        .bg(th.fg(0.09))
}

/// A slow opacity pulse (1.2 s) for skeletons: visible motion that stays
/// calm.
pub fn shimmer<E>(id: impl Into<gpui::ElementId>, element: E) -> AnyElement
where
    E: IntoElement + gpui::Styled + 'static,
{
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1200))
                .repeat()
                .with_easing(pulsating_between(0.45, 1.0)),
            |el, delta| el.opacity(delta),
        )
        .into_any_element()
}

/// An arc turning once a second, centred in a `size` square: the motion
/// for scans and other waits.
pub fn spinner_icon(id: impl Into<gpui::ElementId>, size: f32, color: Hsla) -> AnyElement {
    gpui::svg()
        .path(logos::SPINNER)
        .size(r(size))
        .flex_none()
        .text_color(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(1000)).repeat(),
            |svg, delta| {
                svg.with_transformation(gpui::Transformation::rotate(gpui::percentage(delta)))
            },
        )
        .into_any_element()
}

impl InventoryApp {
    /// Keys appear only when Settings → Keyboard → "Show keyboard hints" is
    /// on.
    pub(super) fn hints(&self) -> bool {
        self.settings.show_key_hints
    }

    /// A keycap for a button, or nothing while hints are off.
    pub(super) fn hint(&self, key: &str) -> Option<AnyElement> {
        self.hints().then(|| keycap(&self.theme, key))
    }

    /// An agent's logo with its name as a tooltip. `off`: faded and grey
    /// (the item is turned off for that agent, or it is not installed),
    /// with `note` after the name ("Codex · off").
    pub(super) fn agent_icon(
        &self,
        id: impl Into<SharedString>,
        client: &str,
        size: f32,
        off: bool,
        note: Option<String>,
    ) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        let name = agent_name(client);
        let text = match note {
            Some(note) => format!("{name} · {note}"),
            None => name,
        };
        let logo: AnyElement = match logos::source(client, !th.dark) {
            Some(source) => img(source)
                .size(r(size))
                .flex_none()
                .grayscale(off)
                .into_any_element(),
            None => div()
                .size(r(size))
                .flex_none()
                .rounded(th.round(3.))
                .bg(th.fg(0.2))
                .into_any_element(),
        };
        div()
            .id(id.into())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .when(off, |d| d.opacity(0.35))
            .child(logo)
            .tooltip(tip(text, th))
    }
}
