//! Settings → Updates, and the one quiet line above the footer when a new
//! Loadglass is out (issue #103, Phase 0: notify only). The CLI does the
//! checking (`crate::version`); this asks it at launch, polls the answer,
//! and draws it. Kept in its own file so `app.rs` only gains a few hooks.

use super::super::{InventoryApp, Tone, open_with_system, r};
use crate::i18n::{t, tf};
use crate::version::{self, Job, Outcome, Report};
use gpui::{AnyElement, ClickEvent, Context, div, prelude::*};
use std::path::Path;

#[derive(Default)]
pub struct VersionState {
    job: Option<Job>,
    /// The CLI's last report.
    report: Option<Report>,
    /// The CLI predates `loadglass update`.
    unsupported: bool,
    error: Option<String>,
    /// Hidden for this session with ✕ (Skip hides it for good).
    dismissed: bool,
    /// A command asked for while another ran, with all its arguments.
    queued: Option<Vec<String>>,
}

impl VersionState {
    pub fn running(&self) -> bool {
        self.job.is_some()
    }
}

impl InventoryApp {
    /// At launch: read the state. Contacts GitHub only if the user turned
    /// checks on and the last check is a day old; the CLI decides.
    pub(in crate::app) fn start_version_check(&mut self, cx: &mut Context<Self>) {
        self.run_version(&["update", "--check", "--json"], cx);
    }

    fn run_version(&mut self, args: &[&str], cx: &mut Context<Self>) {
        if self.version.job.is_some() {
            self.version.queued = Some(args.iter().map(|a| (*a).to_owned()).collect());
            return;
        }
        self.version.error = None;
        self.version.job = Some(version::start(&self.cli, args));
        self.ensure_ticking(cx);
    }

    /// Picks up a finished CLI run (called on every tick).
    pub(in crate::app) fn poll_version(&mut self, cx: &mut Context<Self>) {
        let Some(job) = &self.version.job else { return };
        let done = job.result.lock().ok().and_then(|mut slot| slot.take());
        let Some(done) = done else { return };
        self.version.job = None;
        match done {
            Outcome::Report(report) => {
                self.version.unsupported = false;
                self.version.report = Some(*report);
            }
            Outcome::Unsupported => self.version.unsupported = true,
            Outcome::Failed(error) => self.version.error = Some(error),
        }
        if let Some(next) = self.version.queued.take() {
            let args: Vec<&str> = next.iter().map(String::as_str).collect();
            self.run_version(&args, cx);
        }
        cx.notify();
    }

    fn set_version_check(&mut self, on: bool, cx: &mut Context<Self>) {
        let flag = if on {
            "--enable-check"
        } else {
            "--disable-check"
        };
        self.run_version(&["update", flag, "--check", "--json"], cx);
        cx.notify();
    }

    fn skip_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.run_version(&["update", "--skip", &version, "--json"], cx);
        cx.notify();
    }

    /// Settings → Updates → "Check for new versions".
    pub(super) fn version_setting(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let state = &self.version;
        let report = state.report.as_ref();
        let reason = report.and_then(|r| r.disabled_reason.as_deref());
        let locked = state.unsupported || matches!(reason, Some("environment" | "packager"));
        let on = report.is_some_and(|r| r.enabled);
        let hint = if state.running() {
            None
        } else if state.unsupported {
            Some(t("version.unsupported"))
        } else if let Some(error) = &state.error {
            Some(format!("! {error}"))
        } else {
            report.map(|r| match (reason, r.status.as_str()) {
                (Some("environment"), _) => t("version.offEnv"),
                (Some("packager"), _) => tf(
                    "version.offPackager",
                    &[r.explanation.as_deref().unwrap_or_default()],
                ),
                (Some(_), _) => t("settings.versionCheckHint"),
                (None, "available") => tf(
                    "version.available",
                    &[r.latest_version.as_deref().unwrap_or_default()],
                ),
                (None, "skipped") => tf(
                    "version.skipped",
                    &[r.latest_version.as_deref().unwrap_or_default()],
                ),
                (None, "upToDate") => tf("version.upToDate", &[&r.current_version]),
                (None, "error") => t("version.couldNotCheck"),
                _ => t("settings.versionCheckHint"),
            })
        };
        let toggle = self
            .switch("version-check", on)
            .when(locked, |d| d.opacity(0.5).cursor_default())
            .when(!locked, |d| {
                d.on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !this.version.running() {
                        this.set_version_check(!on, cx)
                    }
                }))
            });
        let mut body = div()
            .flex()
            .flex_col()
            .gap(r(6.))
            .child(div().flex().child(toggle));
        if state.running() {
            // Visible motion while the CLI answers.
            body = body.child(
                div()
                    .flex()
                    .gap(r(6.))
                    .text_size(r(11.5))
                    .text_color(th.fg(0.5))
                    .child(div().text_color(th.accent).child(self.spinner()))
                    .child(t("version.checking")),
            );
        }
        let row = self.setting_row(t("settings.versionCheck"), hint, body.into_any_element());
        div()
            .child(self.settings_group(t("settings.group.updates"), false))
            .child(row)
            .into_any_element()
    }

    /// "Loadglass 0.3.0 is available · What's new · Copy command · Skip this
    /// version · ✕", or the CLI/app mismatch (another snapshot schema, or a
    /// CLI too old to have `update`), above the footer. `None` when there is
    /// nothing to say.
    pub(in crate::app) fn version_notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let th = self.theme;
        if self.version.dismissed {
            return None;
        }
        let report = self.version.report.as_ref();
        // One warning for one cause: an old CLI is named once, with the
        // command that updates it.
        let warning = if self.version.unsupported {
            Some((
                t("version.unsupported"),
                version::INSTALL_COMMAND.to_owned(),
            ))
        } else {
            report
                .and_then(Report::compat)
                .map(|c| (c.message(), c.command))
        };
        let latest = report.and_then(Report::available).map(str::to_owned);
        let tone = if warning.is_some() {
            th.urgent
        } else {
            th.accent
        };
        let text = match (&warning, &latest) {
            (Some((message, _)), _) => format!("! {message}"),
            (None, Some(latest)) => format!("◒ {}", tf("version.available", &[latest])),
            (None, None) => return None,
        };
        let mut actions = div().flex().flex_none().items_center().gap(r(6.));
        if warning.is_none() {
            if let Some(url) = report.and_then(Report::notes_url) {
                actions = actions.child(
                    self.chip("version-notes", t("version.whatsNew"), false, false)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.open_version_url(url.clone(), cx)
                        })),
                );
            }
        }
        let command = match &warning {
            Some((_, command)) => command.clone(),
            None => report.map(Report::command_text).unwrap_or_default(),
        };
        if !command.is_empty() {
            actions = actions.child(
                self.chip("version-copy", t("version.copyCommand"), false, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.copy_text(command.clone(), t("version.copied"), cx)
                    })),
            );
        } else if let Some(url) = report.and_then(Report::download_url) {
            actions = actions.child(
                self.chip("version-download", t("version.download"), false, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.open_version_url(url.clone(), cx)
                    })),
            );
        }
        if let (None, Some(latest)) = (&warning, latest) {
            actions = actions.child(
                self.chip("version-skip", t("version.skip"), false, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.skip_version(latest.clone(), cx)
                    })),
            );
        }
        actions = actions.child(
            self.chip("version-dismiss", "✕".into(), false, false)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.version.dismissed = true;
                    cx.notify();
                })),
        );
        Some(
            div()
                .flex()
                .items_center()
                .gap(r(10.))
                .px(r(10.))
                .py(r(4.))
                .rounded(r(6.))
                .border_1()
                .border_color(gpui::Hsla { a: 0.25, ..tone })
                .bg(gpui::Hsla { a: 0.06, ..tone })
                .text_size(r(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .line_clamp(2)
                        .text_ellipsis()
                        .text_color(if warning.is_some() { tone } else { th.fg(0.8) })
                        .child(text),
                )
                .child(actions)
                .into_any_element(),
        )
    }

    fn open_version_url(&mut self, url: String, cx: &mut Context<Self>) {
        let task = cx
            .background_executor()
            .spawn(async move { open_with_system(Path::new(&url)) });
        cx.spawn(async move |this, cx| {
            if !task.await {
                let _ = this.update(cx, |this, cx| {
                    this.show_toast(t("action.openFailed"), Tone::Bad, cx)
                });
            }
        })
        .detach();
    }
}
