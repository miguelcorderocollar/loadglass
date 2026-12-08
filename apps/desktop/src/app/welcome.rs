//! The first-run welcome: a short sheet over the window, shown once.
//!
//! 1. **Your setup**: the first scan runs right away with its step and
//!    progress bar; when it is in, the agents found (with logos) and the
//!    number of skills, MCP servers, plugins and issues, plus the
//!    always-loaded context estimate. A failed, partial or empty scan says
//!    so and offers Rescan.
//! 2. **What you can do**: three things, one line each.
//! 3. **Make it yours**: the Settings theme chips, applied live; the
//!    current theme is preselected, so Start keeps it.
//!
//! Every number comes from the scan snapshot. Skip (Esc) is on every step.
//! Finishing or skipping saves `welcome_seen = true` in `desktop.toml`;
//! Settings → Welcome (or `w` there) and `--welcome` open it again. The
//! only motion is the scan spinner and progress bar (AGENTS.md: loading
//! states move); there are no decorative transitions.

use super::{InventoryApp, keycap, r};
use crate::i18n::{t, tf, tn};
use crate::logos;
use crate::model::{Inventory, Kind, Owner, client_label};
use gpui::{AnyElement, ClickEvent, Context, KeyDownEvent, Window, div, img, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Setup,
    Abilities,
    Theme,
}

impl Step {
    pub const ALL: [Step; 3] = [Step::Setup, Step::Abilities, Step::Theme];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The next step, or `None` after the last one (finish).
    pub fn next(self) -> Option<Step> {
        Self::ALL.get(self.index() + 1).copied()
    }

    pub fn previous(self) -> Option<Step> {
        self.index().checked_sub(1).map(|i| Self::ALL[i])
    }
}

pub struct Welcome {
    pub step: Step,
}

impl Welcome {
    pub fn new() -> Self {
        Welcome { step: Step::Setup }
    }

    /// Opens on step `n` (1-based), clamped to the steps there are.
    pub fn at(n: usize) -> Self {
        let i = n.clamp(1, Step::ALL.len()) - 1;
        Welcome { step: Step::ALL[i] }
    }
}

/// Whether to open the welcome at launch: `--welcome` always; otherwise
/// once, unless a launch flag already asks for a specific view (captures
/// and hand-offs from other surfaces) or `--no-welcome` is given.
pub fn show_at_launch(seen: bool, forced: bool, suppressed: bool, view_requested: bool) -> bool {
    forced || !(seen || suppressed || view_requested)
}

/// The numbers on the first step, all from one snapshot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Clients found on this machine, sorted by label.
    pub agents: Vec<String>,
    pub skills: usize,
    pub mcps: usize,
    pub plugins: usize,
    pub issues: usize,
    /// Always-loaded tokens of the active skills (0 when unknown).
    pub always_on: u64,
    pub partial: bool,
}

impl Stats {
    /// Counts what is in use: inactive records (caches, stale copies) are
    /// left out, like the Yours…All tabs.
    pub fn of(inv: &Inventory) -> Self {
        let mut stats = Stats {
            agents: inv.clients.clone(),
            partial: inv.status == "partial",
            ..Stats::default()
        };
        for record in &inv.records {
            let live = record.owner != Owner::Inactive;
            match record.kind {
                Kind::Skill if live => {
                    stats.skills += 1;
                    stats.always_on += record.always_on_tokens.unwrap_or(0);
                }
                Kind::Mcp if live => stats.mcps += 1,
                Kind::Plugin if live => stats.plugins += 1,
                Kind::Issue => stats.issues += 1,
                _ => {}
            }
        }
        stats
    }
}

impl InventoryApp {
    pub(super) fn open_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_overlay(window, cx);
        self.welcome = Some(Welcome::new());
        window.focus(&self.focus);
        cx.notify();
    }

    /// Skip or finish: either way it counts as seen.
    fn close_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.welcome = None;
        if !self.settings.welcome_seen {
            self.settings.welcome_seen = true;
            self.save_settings();
        }
        window.focus(&self.focus);
        cx.notify();
    }

    fn welcome_go(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(welcome) = &mut self.welcome else {
            return;
        };
        let target = if forward {
            welcome.step.next()
        } else {
            welcome.step.previous().or(Some(welcome.step))
        };
        match target {
            Some(step) => welcome.step = step,
            None => return self.close_welcome(window, cx),
        }
        cx.notify();
    }

    /// Keys while the welcome is open; true when handled.
    pub(super) fn welcome_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(step) = self.welcome.as_ref().map(|w| w.step) else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        let typed = event.keystroke.key_char.as_deref().unwrap_or_default();
        let shift = event.keystroke.modifiers.shift;
        match (key, typed) {
            ("escape", _) => self.close_welcome(window, cx),
            ("enter", _) | ("right", _) | (_, "l") | (_, "n") => self.welcome_go(true, window, cx),
            ("tab", _) => self.welcome_go(!shift, window, cx),
            ("left", _) | ("backspace", _) | (_, "h") | (_, "b") => {
                self.welcome_go(false, window, cx)
            }
            (_, "r") | (_, "R") => {
                self.rescan(cx);
                cx.notify();
            }
            ("down", _) | (_, "j") | (_, "t") if step == Step::Theme => self.cycle_theme(1, cx),
            ("up", _) | (_, "k") | (_, "T") if step == Step::Theme => self.cycle_theme(-1, cx),
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------ rendering

    /// Settings → Welcome: reopen the welcome.
    pub(super) fn welcome_setting(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let row = div()
            .flex()
            .items_center()
            .gap(r(8.))
            .child(
                self.chip("welcome-again", t("welcome.showAgain"), false, false)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_welcome(window, cx)
                    })),
            )
            .child(keycap(&th, "w"));
        self.setting_row(t("welcome.settingsRow"), None, row.into_any_element())
    }

    fn welcome_button(
        &self,
        id: &'static str,
        label: String,
        key: &str,
        primary: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        div()
            .id(id)
            .flex()
            .flex_none()
            .items_center()
            .gap(r(8.))
            .h(r(32.))
            .px(r(14.))
            .rounded(th.round(3.))
            .border_1()
            .border_color(if primary { th.accent } else { th.fg(0.25) })
            .when(primary, |d| d.bg(th.surface).font_weight(th.strong))
            .text_size(r(13.))
            .cursor_pointer()
            .hover(|s| s.bg(th.fg(0.07)))
            .child(label)
            .child(keycap(&th, key))
    }

    pub(super) fn render_welcome(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let step = self.welcome.as_ref()?.step;
        let th = self.theme;
        let (title, lead, body) = match step {
            Step::Setup => (
                t("welcome.title"),
                t("welcome.tagline"),
                self.welcome_setup(cx),
            ),
            Step::Abilities => (
                t("welcome.doTitle"),
                t("welcome.doLead"),
                self.welcome_abilities(),
            ),
            Step::Theme => (
                t("desktop.welcome.themeTitle"),
                t("desktop.welcome.themeLead"),
                self.welcome_theme(cx),
            ),
        };
        let last = step.next().is_none();
        let index = step.index();

        let mut dots = div().flex().items_center().gap(r(6.));
        for i in 0..Step::ALL.len() {
            dots = dots.child(div().size(r(7.)).rounded_full().bg(if i == index {
                th.accent
            } else {
                th.fg(0.2)
            }));
        }

        let mut nav = div().flex().items_center().gap(r(8.));
        if step.previous().is_some() {
            nav = nav.child(
                self.welcome_button("welcome-back", t("welcome.back"), "←", false)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.welcome_go(false, window, cx)
                    })),
            );
        }
        nav = nav.child(
            self.welcome_button(
                "welcome-next",
                t(if last {
                    "welcome.start"
                } else {
                    "welcome.next"
                }),
                "↵",
                true,
            )
            .on_click(
                cx.listener(|this, _: &ClickEvent, window, cx| this.welcome_go(true, window, cx)),
            ),
        );

        let header = div()
            .flex()
            .items_center()
            .gap(r(10.))
            .child(img(logos::brand()).size(r(22.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .text_size(r(12.5))
                    .text_color(th.fg(0.6))
                    .child(tf(
                        "welcome.stepOf",
                        &[&(index + 1).to_string(), &Step::ALL.len().to_string()],
                    )),
            )
            .child(
                div()
                    .id("welcome-skip")
                    .flex()
                    .items_center()
                    .gap(r(6.))
                    .px(r(6.))
                    .text_size(r(12.5))
                    .text_color(th.fg(0.65))
                    .cursor_pointer()
                    .hover(|s| s.text_color(th.foreground))
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.close_welcome(window, cx)
                    }))
                    .child(t("welcome.skip"))
                    .child(keycap(&th, "Esc")),
            );

        Some(
            div()
                .id("welcome")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::Hsla {
                    a: 0.82,
                    ..th.background
                })
                .occlude()
                .child(
                    div()
                        .id("welcome-card")
                        .w(r(680.))
                        .max_w_full()
                        .max_h(gpui::relative(0.92))
                        .flex()
                        .flex_col()
                        .bg(th.panel)
                        .border_1()
                        .border_color(th.fg(if th.cards { 0.14 } else { 0.2 }))
                        .rounded(th.round(5.))
                        .shadow_lg()
                        .child(div().px(r(28.)).pt(r(20.)).child(header))
                        .child(
                            div()
                                .id("welcome-body")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(r(28.))
                                .pt(r(18.))
                                .pb(r(8.))
                                .flex()
                                .flex_col()
                                .gap(r(6.))
                                .child(div().text_size(r(22.)).font_weight(th.strong).child(title))
                                .child(div().text_size(r(14.)).text_color(th.fg(0.7)).child(lead))
                                .child(div().pt(r(16.)).child(body)),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px(r(28.))
                                .py(r(16.))
                                .mt(r(8.))
                                .border_t_1()
                                .border_color(th.fg(0.1))
                                .child(dots)
                                .child(nav),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Step 1: the scan as it runs, then what it found.
    fn welcome_setup(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let scanning = self.job.is_some();
        let mut col = div().flex().flex_col().gap(r(14.));

        // The scan: step text with a spinner and the progress bar.
        if scanning {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(r(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(r(8.))
                            .min_w_0()
                            .text_size(r(12.5))
                            .child(div().text_color(th.accent).child(self.spinner()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_color(th.fg(0.7))
                                    .overflow_hidden()
                                    .line_clamp(1)
                                    .text_ellipsis()
                                    .child(self.progress_text()),
                            ),
                    )
                    .child(self.progress_bar(624.)),
            );
        }

        let stats = self.inventory.as_ref().map(Stats::of);
        let failed = !scanning && stats.is_none();
        if failed {
            let reason = self
                .last_error
                .clone()
                .unwrap_or_else(|| t("footer.noScan"));
            return col
                .child(
                    div()
                        .text_size(r(13.))
                        .text_color(th.urgent)
                        .child(tf("welcome.failed", &[&reason])),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(r(10.))
                        .child(self.rescan_button(cx))
                        .child(
                            div()
                                .text_size(r(12.))
                                .text_color(th.fg(0.6))
                                .child(t("welcome.failedNext")),
                        ),
                )
                .into_any_element();
        }

        // Numbers: placeholders while the first scan runs.
        let value = |n: Option<usize>| n.map_or_else(|| "–".to_owned(), |n| n.to_string());
        let tiles = [
            (Kind::Skill, stats.as_ref().map(|s| s.skills)),
            (Kind::Mcp, stats.as_ref().map(|s| s.mcps)),
            (Kind::Plugin, stats.as_ref().map(|s| s.plugins)),
            (Kind::Issue, stats.as_ref().map(|s| s.issues)),
        ];
        let mut row = div().flex().gap(r(10.));
        for (kind, n) in tiles {
            let warn = kind == Kind::Issue && n.unwrap_or(0) > 0;
            row = row.child(
                div()
                    .flex_1()
                    .min_w(r(120.))
                    .flex()
                    .flex_col()
                    .gap(r(2.))
                    .px(r(14.))
                    .py(r(10.))
                    .rounded(th.round(3.))
                    .border_1()
                    .border_color(if warn { th.warning } else { th.fg(0.14) })
                    .bg(th.background)
                    .child(
                        div()
                            .text_size(r(26.))
                            .font_weight(th.strong)
                            .text_color(if n.is_none() {
                                th.fg(0.4)
                            } else if warn {
                                th.warning
                            } else {
                                th.foreground
                            })
                            .child(value(n)),
                    )
                    .child(
                        div()
                            .text_size(r(12.5))
                            .text_color(th.fg(0.65))
                            .child(kind.tab_label()),
                    ),
            );
        }

        // Agents found, with their logos.
        let agents = match &stats {
            Some(stats) if stats.agents.is_empty() => div()
                .flex()
                .items_center()
                .gap(r(10.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(r(13.))
                        .text_color(th.warning)
                        .child(t("welcome.noAgents")),
                )
                .child(self.rescan_button(cx))
                .into_any_element(),
            Some(stats) => {
                let mut logos = div().flex().flex_wrap().gap(r(8.));
                for client in &stats.agents {
                    logos = logos.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(r(6.))
                            .h(r(28.))
                            .px(r(9.))
                            .rounded(th.round(2.))
                            .border_1()
                            .border_color(th.fg(0.14))
                            .text_size(r(12.5))
                            .child(self.logo(client, 15.))
                            .child(client_label(client)),
                    );
                }
                div()
                    .flex()
                    .flex_col()
                    .gap(r(8.))
                    .child(div().text_size(r(13.)).font_weight(th.strong).child(tn(
                        "welcome.agents",
                        stats.agents.len(),
                        &[],
                    )))
                    .child(logos)
                    .into_any_element()
            }
            None => div()
                .text_size(r(13.))
                .text_color(th.fg(0.5))
                .child(t("welcome.agentsPending"))
                .into_any_element(),
        };

        col = col
            .child(
                div()
                    .text_size(r(11.5))
                    .font_weight(th.strong)
                    .text_color(th.fg(0.55))
                    .child(t("welcome.found").to_uppercase()),
            )
            .child(agents)
            .child(row);
        if let Some(stats) = &stats {
            if stats.always_on > 0 {
                col = col.child(div().text_size(r(12.5)).text_color(th.fg(0.65)).child(tn(
                    "footer.alwaysLoaded",
                    stats.always_on as usize,
                    &[],
                )));
            }
            // A partial scan, or a rescan that failed over earlier results.
            let note = if stats.partial {
                Some(t("welcome.partial"))
            } else {
                self.last_error
                    .as_ref()
                    .map(|error| tf("welcome.failed", &[error]))
            };
            if let Some(note) = note {
                col = col.child(div().text_size(r(12.5)).text_color(th.warning).child(note));
            }
        }
        col.into_any_element()
    }

    fn rescan_button(&self, cx: &mut Context<Self>) -> AnyElement {
        self.welcome_button("welcome-rescan", t("welcome.rescan"), "r", false)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.rescan(cx);
                cx.notify();
            }))
            .into_any_element()
    }

    /// Step 2: three things to try, one line each.
    fn welcome_abilities(&self) -> AnyElement {
        let th = self.theme;
        let items = [
            ("◎", "welcome.do.inspect", "welcome.do.inspectHint", None),
            ("⏻", "welcome.do.disable", "welcome.do.disableHint", None),
            ("⇄", "welcome.do.link", "welcome.do.linkHint", Some("L")),
        ];
        let mut col = div().flex().flex_col().gap(r(12.));
        for (glyph, title, hint, key) in items {
            col = col.child(
                div()
                    .flex()
                    .items_start()
                    .gap(r(14.))
                    .p(r(12.))
                    .rounded(th.round(3.))
                    .border_1()
                    .border_color(th.fg(0.12))
                    .bg(th.background)
                    .child(
                        div()
                            .size(r(34.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(th.round(3.))
                            .bg(th.surface)
                            .text_color(th.accent)
                            .text_size(r(17.))
                            .child(glyph),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(r(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(r(8.))
                                    .text_size(r(14.))
                                    .font_weight(th.strong)
                                    .child(t(title))
                                    .children(key.map(|k| keycap(&th, k))),
                            )
                            .child(
                                div()
                                    .text_size(r(12.5))
                                    .text_color(th.fg(0.65))
                                    .child(t(hint)),
                            ),
                    ),
            );
        }
        col.into_any_element()
    }

    /// Step 3: the Settings theme chips, applied live.
    fn welcome_theme(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let mut chips = div().flex().flex_wrap().gap(r(8.));
        for preview in self.previews.iter().copied() {
            let id = preview.id;
            chips =
                chips.child(self.theme_chip(preview, th.id == id).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.set_theme(id, cx)),
                ));
        }
        div()
            .flex()
            .flex_col()
            .gap(r(12.))
            .child(chips)
            .child(
                div()
                    .text_size(r(12.5))
                    .text_color(th.fg(0.65))
                    .child(t(&th.id.hint_key())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(6.))
                    .text_size(r(12.))
                    .text_color(th.fg(0.55))
                    .child(keycap(&th, "↑↓"))
                    .child(t("desktop.welcome.themeKeys")),
            )
            .child(
                div()
                    .pt(r(6.))
                    .text_size(r(12.))
                    .text_color(th.fg(0.55))
                    .child(t("welcome.reopen")),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_forward_and_back() {
        assert_eq!(Step::Setup.next(), Some(Step::Abilities));
        assert_eq!(Step::Abilities.next(), Some(Step::Theme));
        assert_eq!(Step::Theme.next(), None);
        assert_eq!(Step::Setup.previous(), None);
        assert_eq!(Step::Theme.previous(), Some(Step::Abilities));
        assert_eq!(Step::Theme.index(), 2);
        assert_eq!(Welcome::at(2).step, Step::Abilities);
        assert_eq!(Welcome::at(0).step, Step::Setup);
        assert_eq!(Welcome::at(9).step, Step::Theme);
    }

    #[test]
    fn shows_once_unless_forced_or_a_view_is_requested() {
        assert!(show_at_launch(false, false, false, false));
        assert!(!show_at_launch(true, false, false, false));
        assert!(!show_at_launch(false, false, true, false));
        assert!(!show_at_launch(false, false, false, true));
        // --welcome wins over everything.
        assert!(show_at_launch(true, true, true, true));
    }

    #[test]
    fn stats_count_what_is_in_use() {
        let inv = Inventory::from_snapshot(&crate::fixture::snapshot("partial"));
        let stats = Stats::of(&inv);
        assert!(stats.partial);
        assert_eq!(stats.agents, inv.clients);
        let live = |kind: Kind| {
            inv.records
                .iter()
                .filter(|r| r.kind == kind && r.owner != Owner::Inactive)
                .count()
        };
        assert_eq!(stats.skills, live(Kind::Skill));
        assert_eq!(stats.mcps, live(Kind::Mcp));
        assert_eq!(stats.plugins, live(Kind::Plugin));
        assert_eq!(
            stats.issues,
            inv.records.iter().filter(|r| r.kind == Kind::Issue).count()
        );
        assert!(stats.skills > 0);
        // Inactive copies are not counted.
        assert!(inv.records.iter().filter(|r| r.kind == Kind::Skill).count() >= stats.skills);
    }
}
