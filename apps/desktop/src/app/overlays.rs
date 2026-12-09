//! Sheets over the inventory: Settings, the install/add-MCP form, the
//! link/unlink client picker, and the manage dialog (dry-run plan →
//! confirm → step-by-step progress → result).

mod agents;
pub(super) use agents::AgentsState;

use super::{InventoryApp, bar, keycap, r};
use crate::i18n::{self, t, tf};
use crate::input::TextInput;
use crate::manage::{self, ManageRequest};
use crate::model::{Kind, Owner, client_label};
use crate::runner::{self, Finish, Phase, Plan, Status};
use crate::settings;
use crate::theme::{Mode, Theme, ThemeId};
use crate::zoom;
use gpui::{
    AnyElement, ClickEvent, Context, Entity, Focusable, KeyDownEvent, SharedString, Window, div,
    prelude::*,
};

pub enum Overlay {
    None,
    Settings,
    Form(Form),
    Picker(Picker),
    Manage(Flow),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    InstallSkill,
    AddMcp,
}

pub struct Form {
    pub kind: FormKind,
    pub inputs: Vec<Entity<TextInput>>,
    /// Installed clients the tool supports, and whether each is chosen.
    pub clients: Vec<(String, bool)>,
    /// Inputs first, then clients.
    pub focus: usize,
    pub error: Option<String>,
    /// Focus the first input on the next frame (it is not in the tree yet).
    pub focus_pending: bool,
}

impl Form {
    fn slots(&self) -> usize {
        self.inputs.len() + self.clients.len()
    }

    fn client_focus(&self) -> Option<usize> {
        self.focus
            .checked_sub(self.inputs.len())
            .filter(|i| *i < self.clients.len())
    }

    fn selected_clients(&self) -> Vec<String> {
        self.clients
            .iter()
            .filter(|(_, on)| *on)
            .map(|(c, _)| c.clone())
            .collect()
    }

    fn toggle_all(&mut self) {
        let all = self.clients.iter().all(|(_, on)| *on);
        for (_, on) in &mut self.clients {
            *on = !all;
        }
    }

    /// Validates and builds the request (the TUI's `Form::submit`).
    fn submit(&self, cx: &gpui::App) -> Result<ManageRequest, String> {
        let clients = self.selected_clients();
        if !self.clients.is_empty() && clients.is_empty() {
            return Err(t("add.errorNoClient"));
        }
        let value = |i: usize| {
            self.inputs
                .get(i)
                .map(|input| input.read(cx).text().trim().to_owned())
                .unwrap_or_default()
        };
        let home = std::env::var("HOME").unwrap_or_default();
        match self.kind {
            FormKind::InstallSkill => {
                let source = value(0);
                if source.is_empty() {
                    return Err(t("add.errorSourceEmpty"));
                }
                manage::install_skill_request(&source, &clients, &home)
            }
            FormKind::AddMcp => {
                let target = value(0);
                if target.is_empty() {
                    return Err(t("add.errorTargetEmpty"));
                }
                manage::add_mcp_request(&target, &value(1), &clients)
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickerAction {
    Link,
    Unlink,
}

pub struct Picker {
    pub action: PickerAction,
    pub record_id: String,
    pub name: String,
    pub options: Vec<String>,
    pub selected: usize,
}

pub struct Flow {
    pub request: ManageRequest,
    pub job: runner::Job,
    /// The `--yes` run has started (the plan was confirmed).
    pub executing: bool,
    /// The current job reached a resting phase and was handled.
    pub settled: bool,
    /// The plan is a native link/unlink or config edit (no tool to find).
    pub link_only: bool,
}

impl InventoryApp {
    // ------------------------------------------------------------- keyboard

    /// Picks a theme from Settings: applied at once and saved.
    pub(super) fn set_theme(&mut self, id: ThemeId, cx: &mut Context<Self>) {
        self.run_theme = None;
        self.settings.theme = id;
        self.save_settings();
        self.apply_theme(cx);
    }

    /// The next (`step` 1) or previous (-1) theme in picker order.
    pub(super) fn cycle_theme(&mut self, step: isize, cx: &mut Context<Self>) {
        let all = ThemeId::ALL;
        let at = all.iter().position(|t| *t == self.theme.id).unwrap_or(0) as isize;
        let next = (at + step).rem_euclid(all.len() as isize) as usize;
        self.set_theme(all[next], cx);
    }

    /// Keys while a sheet is open; true when handled.
    pub(super) fn overlay_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;
        let typed = event.keystroke.key_char.clone().unwrap_or_default();
        match &mut self.overlay {
            Overlay::None => false,
            Overlay::Settings => {
                match (key, typed.as_str()) {
                    ("escape", _) | (_, ",") | (_, "q") => self.close_overlay(window, cx),
                    (_, "+") | (_, "=") => self.zoom_by(zoom::Command::In, cx),
                    (_, "-") => self.zoom_by(zoom::Command::Out, cx),
                    (_, "0") => self.zoom_by(zoom::Command::Reset, cx),
                    (_, "t") => self.cycle_theme(1, cx),
                    (_, "T") => self.cycle_theme(-1, cx),
                    (_, "w") => self.open_welcome(window, cx),
                    _ => return false,
                }
                true
            }
            Overlay::Picker(picker) => {
                match (key, typed.as_str()) {
                    ("escape", _) | (_, "q") => {
                        self.close_overlay(window, cx);
                    }
                    ("up", _) | (_, "k") => picker.selected = picker.selected.saturating_sub(1),
                    ("down", _) | (_, "j") => {
                        picker.selected = (picker.selected + 1).min(picker.options.len() - 1)
                    }
                    ("enter", _) => {
                        let (action, id, choice) = (
                            picker.action,
                            picker.record_id.clone(),
                            picker.options[picker.selected].clone(),
                        );
                        self.pick(action, &id, &choice, cx);
                    }
                    _ => return false,
                }
                cx.notify();
                true
            }
            Overlay::Form(form) => {
                let in_clients = form.client_focus().is_some();
                match key {
                    "escape" => {
                        self.close_overlay(window, cx);
                        return true;
                    }
                    "tab" | "down" | "up" => {
                        let step: isize = if key == "up" || (key == "tab" && shift) {
                            -1
                        } else {
                            1
                        };
                        let slots = form.slots().max(1) as isize;
                        form.focus = (form.focus as isize + step).rem_euclid(slots) as usize;
                    }
                    "enter" => {
                        self.submit_form(cx);
                        return true;
                    }
                    "space" if in_clients => {
                        if let Some(i) = form.client_focus() {
                            form.clients[i].1 = !form.clients[i].1;
                            form.error = None;
                        }
                    }
                    "a" if in_clients => {
                        form.toggle_all();
                        form.error = None;
                    }
                    _ => return false,
                }
                let target = form.inputs.get(form.focus).cloned();
                match target {
                    Some(input) => window.focus(&input.focus_handle(cx)),
                    None => window.focus(&self.focus),
                }
                cx.notify();
                true
            }
            Overlay::Manage(flow) => {
                let phase = flow.job.phase();
                match (&phase, key, typed.as_str()) {
                    (Phase::Planned(_), "enter", _) | (Phase::Planned(_), _, "y") => {
                        self.confirm_manage(cx)
                    }
                    (Phase::Running { .. }, _, _) | (Phase::Planning, _, _)
                        if key == "escape" || typed == "s" =>
                    {
                        // Stop the CLI (it stops its own child); the result
                        // still arrives and is shown.
                        self.stop_manage();
                    }
                    (_, "escape", _) | (_, "enter", _) | (_, _, "n") | (_, _, "q") => {
                        if !matches!(phase, Phase::Planning | Phase::Running { .. }) {
                            self.close_overlay(window, cx)
                        }
                    }
                    _ => return false,
                }
                cx.notify();
                true
            }
        }
    }

    fn submit_form(&mut self, cx: &mut Context<Self>) {
        let Overlay::Form(form) = &mut self.overlay else {
            return;
        };
        match form.submit(cx) {
            Ok(request) => self.start_manage(request, cx),
            Err(message) => {
                form.error = Some(message);
                cx.notify();
            }
        }
    }

    // ------------------------------------------------------------ rendering

    pub(super) fn render_overlay(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (title, body, width): (String, AnyElement, f32) = match &self.overlay {
            Overlay::None => return None,
            Overlay::Settings => (t("settings.title"), self.settings_sheet(cx), 640.),
            Overlay::Form(_) => (t("header.add"), self.form_sheet(window, cx), 620.),
            Overlay::Picker(picker) => {
                let key = match picker.action {
                    PickerAction::Link => "desktop.pickLink",
                    PickerAction::Unlink => "desktop.pickUnlink",
                };
                (tf(key, &[&picker.name]), self.picker_sheet(cx), 460.)
            }
            Overlay::Manage(flow) => (flow.request.label.clone(), self.manage_sheet(cx), 680.),
        };
        let th = self.theme;
        let busy = matches!(&self.overlay, Overlay::Manage(flow) if !flow.settled);
        Some(
            div()
                .id("overlay")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(gpui::Hsla {
                    a: 0.55,
                    ..th.background
                })
                .occlude()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    if !busy {
                        this.close_overlay(window, cx)
                    }
                }))
                .child(
                    div()
                        .id("sheet")
                        .w(r(width))
                        .max_w_full()
                        .max_h(gpui::relative(0.9))
                        .flex()
                        .flex_col()
                        .bg(th.panel)
                        .border_1()
                        .border_color(th.fg(if th.cards { 0.14 } else { 0.2 }))
                        .rounded(th.round(4.))
                        .shadow_lg()
                        // Clicks inside the sheet do not close it.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(r(12.))
                                .px(r(20.))
                                .pt(r(16.))
                                .pb(r(10.))
                                .border_b_1()
                                .border_color(th.fg(0.1))
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(r(15.))
                                        .font_weight(th.strong)
                                        .overflow_hidden()
                                        .line_clamp(1)
                                        .text_ellipsis()
                                        .child(title),
                                )
                                .when(!busy, |d| {
                                    d.child(
                                        div()
                                            .id("sheet-close")
                                            .flex_none()
                                            .px(r(6.))
                                            .text_color(th.fg(0.55))
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(th.foreground))
                                            .on_click(cx.listener(
                                                |this, _: &ClickEvent, window, cx| {
                                                    this.close_overlay(window, cx)
                                                },
                                            ))
                                            .child("✕"),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("sheet-body")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .px(r(20.))
                                .py(r(14.))
                                .child(body),
                        ),
                )
                .into_any_element(),
        )
    }

    /// A selectable chip (Settings choices, form clients).
    pub(super) fn chip(
        &self,
        id: impl Into<SharedString>,
        label: String,
        selected: bool,
        focused: bool,
    ) -> gpui::Stateful<gpui::Div> {
        let th = self.theme;
        div()
            .id(id.into())
            .flex()
            .items_center()
            .gap(r(6.))
            .h(r(26.))
            .px(r(9.))
            .rounded(th.round(2.))
            .border_1()
            .border_color(if focused {
                th.accent
            } else if selected {
                th.fg(0.5)
            } else {
                th.fg(0.18)
            })
            .when(selected, |d| d.bg(th.surface).font_weight(th.strong))
            .text_size(r(12.5))
            .text_color(th.fg(if selected { 1.0 } else { 0.75 }))
            .cursor_pointer()
            .hover(|s| s.border_color(th.fg(0.6)))
            .child(label)
    }

    /// A theme chip: a swatch of its background with its accent, and its
    /// name. A theme that follows the system shows its light and dark
    /// backgrounds side by side. Applied on click; `t` / `T` cycle while
    /// Settings is open.
    pub(super) fn theme_chip(&self, p: Theme, selected: bool) -> gpui::Stateful<gpui::Div> {
        let half = |t: Theme| div().flex_1().h_full().bg(t.background);
        let base = div()
            .size(r(16.))
            .flex_none()
            .relative()
            .flex()
            .overflow_hidden()
            .rounded(r(4.))
            .border_1()
            .border_color(p.fg(0.3));
        let base = if p.id.mode() == Mode::System {
            base.child(half(Theme::resolve(p.id, false, self.fonts)))
                .child(half(Theme::resolve(p.id, true, self.fonts)))
        } else {
            base.bg(p.background)
        };
        let swatch = base.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(r(6.)).rounded_full().bg(p.accent)),
        );
        self.chip(
            format!("theme-{}", p.id.id()),
            String::new(),
            selected,
            false,
        )
        .child(swatch)
        .child(t(&p.id.label_key()))
    }

    /// The theme chips in three labelled rows (follows your system, light,
    /// dark), so a light theme is never picked by surprise.
    pub(super) fn theme_groups(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let mut groups = div().flex().flex_col().gap(r(8.));
        for mode in Mode::ALL {
            let mut chips = div().flex().flex_wrap().gap(r(6.));
            for preview in self.previews.iter().copied() {
                if preview.id.mode() != mode {
                    continue;
                }
                let id = preview.id;
                chips = chips.child(self.theme_chip(preview, th.id == id).on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.set_theme(id, cx)),
                ));
            }
            groups = groups.child(
                div()
                    .flex()
                    .items_center()
                    .gap(r(10.))
                    .child(
                        div()
                            .w(r(120.))
                            .flex_none()
                            .text_size(r(11.5))
                            .text_color(th.fg(0.55))
                            .child(t(mode.label_key())),
                    )
                    .child(chips),
            );
        }
        groups.into_any_element()
    }

    pub(super) fn setting_row(
        &self,
        label: String,
        hint: Option<String>,
        choices: AnyElement,
    ) -> AnyElement {
        let th = self.theme;
        div()
            .flex()
            .gap(r(14.))
            .py(r(8.))
            .child(
                div()
                    .w(r(150.))
                    .flex_none()
                    .pt(r(4.))
                    .text_size(r(12.5))
                    .text_color(th.fg(0.6))
                    .child(label),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(r(6.))
                    .child(choices)
                    .children(hint.map(|h| {
                        div()
                            .text_size(r(11.5))
                            .text_color(th.fg(0.5))
                            .child(h)
                            .into_any_element()
                    })),
            )
            .into_any_element()
    }

    fn settings_sheet(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let s = &self.settings;
        let mut col = div().flex().flex_col();

        // Zoom.
        let zoom_row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(r(6.))
            .child(self.chip("zoom-out", "−".into(), false, false).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_by(zoom::Command::Out, cx)),
            ))
            .child(
                div()
                    .w(r(56.))
                    .flex()
                    .justify_center()
                    .font_weight(th.strong)
                    .child(format!("{}%", zoom::percent(self.zoom))),
            )
            .child(self.chip("zoom-in", "+".into(), false, false).on_click(
                cx.listener(|this, _: &ClickEvent, _, cx| this.zoom_by(zoom::Command::In, cx)),
            ))
            .child(
                self.chip("zoom-reset", t("desktop.zoomReset"), false, false)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.zoom_by(zoom::Command::Reset, cx)
                    })),
            )
            .child(keycap(&th, "Ctrl =  −  0"));
        col =
            col.child(self.setting_row(t("desktop.zoomLabel"), None, zoom_row.into_any_element()));

        // Opens on: kind, then owner group.
        let mut kinds = div().flex().flex_wrap().gap(r(6.));
        for kind in Kind::ALL {
            kinds = kinds.child(
                self.chip(
                    format!("open-kind-{}", kind.id()),
                    kind.tab_label(),
                    s.default_kind == kind,
                    false,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.settings.default_kind = kind;
                    this.save_settings();
                    cx.notify();
                })),
            );
        }
        col = col.child(self.setting_row(t("settings.opensOn"), None, kinds.into_any_element()));
        let mut owners = div().flex().flex_wrap().gap(r(6.));
        for owner in Owner::TABS {
            owners = owners.child(
                self.chip(
                    format!("open-owner-{}", owner.id()),
                    owner.tab_label(),
                    s.default_owner == owner,
                    false,
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.settings.default_owner = owner;
                    this.save_settings();
                    cx.notify();
                })),
            );
        }
        col =
            col.child(self.setting_row(t("desktop.ownerDefault"), None, owners.into_any_element()));
        col = col.child(self.agents_row(cx));

        // Remember search and filters.
        let mut remember = div().flex().gap(r(6.));
        for (on, label) in [(true, t("settings.on")), (false, t("settings.off"))] {
            remember = remember.child(
                self.chip(format!("remember-{on}"), label, s.remember == on, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.settings.remember = on;
                        if on {
                            this.remember_browse_state();
                        } else {
                            this.settings.saved = settings::Saved::default();
                            this.save_settings();
                        }
                        cx.notify();
                    })),
            );
        }
        col =
            col.child(self.setting_row(t("settings.remember"), None, remember.into_any_element()));

        // Theme: chips grouped into system / light / dark, applied on click.
        let themes = self.theme_groups(cx);
        col = col.child(self.setting_row(
            t("desktop.theme"),
            Some(format!(
                "{} · {}",
                t(&self.theme.id.hint_key()),
                t("desktop.themeHint")
            )),
            themes.into_any_element(),
        ));

        // Language.
        let mut languages = div().flex().flex_wrap().gap(r(6.));
        let current = i18n::language();
        let mut options: Vec<(String, String)> = vec![(
            String::new(),
            format!("{} ({})", t("desktop.languageAuto"), i18n::detect()),
        )];
        options.extend(
            i18n::LANGUAGES
                .iter()
                .map(|c| ((*c).to_owned(), language_name(c))),
        );
        for (code, label) in options {
            let selected = if code.is_empty() {
                s.language.is_empty()
            } else {
                s.language == code
            };
            let value = code.clone();
            languages = languages.child(
                self.chip(format!("lang-{code}"), label, selected, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.settings.language = value.clone();
                        this.save_settings();
                        this.apply_language(cx);
                    })),
            );
        }
        col = col.child(self.setting_row(
            t("desktop.language"),
            Some(format!("{}: {current}", t("settings.showing"))),
            languages.into_any_element(),
        ));

        // First-run welcome (app/welcome.rs).
        col = col.child(self.welcome_setting(cx));

        // Where it is saved, or why it could not be.
        let footer = match (&self.settings_error, settings::path()) {
            (Some(error), _) => div()
                .text_color(th.urgent)
                .child(tf("settings.saveFailed", &[error])),
            (None, Some(path)) => div().text_color(th.fg(0.5)).child(tf(
                "settings.footer",
                &[&self.inventory.as_ref().map_or_else(
                    || path.display().to_string(),
                    |i| i.short_path(&path.display().to_string()),
                )],
            )),
            (None, None) => div()
                .text_color(th.warning)
                .child(t("desktop.settingsNoPath")),
        };
        col.child(
            div()
                .pt(r(12.))
                .mt(r(6.))
                .border_t_1()
                .border_color(th.fg(0.1))
                .text_size(r(11.5))
                .flex()
                .flex_col()
                .gap(r(4.))
                .child(footer)
                .child(
                    div()
                        .text_color(th.fg(0.45))
                        .child(t("desktop.settingsKeys")),
                ),
        )
        .into_any_element()
    }

    fn form_sheet(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Overlay::Form(form) = &self.overlay else {
            return div().into_any_element();
        };
        let kind = form.kind;
        // Tabs: install skill / add MCP server.
        let mut tabs = div().flex().gap(r(6.)).pb(r(10.));
        for (value, key) in [
            (FormKind::InstallSkill, "add.tabSkill"),
            (FormKind::AddMcp, "add.tabMcp"),
        ] {
            tabs = tabs.child(
                self.chip(format!("form-tab-{key}"), t(key), kind == value, false)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if !matches!(&this.overlay, Overlay::Form(f) if f.kind == value) {
                            this.open_form(value, cx);
                            cx.notify();
                        }
                    })),
            );
        }
        let intro = t(match kind {
            FormKind::InstallSkill => "add.skillIntro",
            FormKind::AddMcp => "add.mcpIntro",
        });
        let mut col = div()
            .flex()
            .flex_col()
            .gap(r(8.))
            .child(tabs)
            .child(div().text_size(r(12.5)).text_color(th.fg(0.7)).child(intro));
        for (i, input) in form.inputs.iter().enumerate() {
            let focused = input.focus_handle(cx).is_focused(window);
            col = col.child(
                div()
                    .h(r(36.))
                    .px(r(10.))
                    .flex()
                    .items_center()
                    .border_1()
                    .border_color(if focused { th.accent } else { th.fg(0.2) })
                    .bg(th.fg(0.03))
                    .text_size(r(13.))
                    .when(i == 0, |d| d.mt(r(4.)))
                    .child(input.clone()),
            );
        }
        // Clients.
        let mut clients = div().flex().flex_wrap().gap(r(6.));
        if form.clients.is_empty() {
            clients = clients.child(
                div()
                    .text_size(r(12.5))
                    .text_color(th.warning)
                    .child(t("add.noTargets")),
            );
        }
        let client_focus = form.client_focus();
        for (i, (client, on)) in form.clients.iter().enumerate() {
            let focused = client_focus == Some(i);
            clients = clients.child(
                self.chip(format!("form-client-{client}"), String::new(), *on, focused)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if let Overlay::Form(form) = &mut this.overlay {
                            form.clients[i].1 = !form.clients[i].1;
                            form.error = None;
                        }
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_color(th.accent)
                            .child(if *on { "☑" } else { "☐" }),
                    )
                    .child(self.logo(client, 14.))
                    .child(client_label(client)),
            );
        }
        col = col.child(
            div()
                .pt(r(8.))
                .text_size(r(12.))
                .text_color(th.fg(0.6))
                .child(t("add.installFor")),
        );
        col = col.child(clients);
        if let Some(error) = &form.error {
            col = col.child(
                div()
                    .pt(r(4.))
                    .text_size(r(12.5))
                    .text_color(th.urgent)
                    .child(error.clone()),
            );
        }
        let mut buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(r(8.))
            .pt(r(12.))
            .child(
                self.button(
                    "form-submit",
                    t("desktop.reviewPlan"),
                    cx.listener(|this, _: &ClickEvent, _, cx| this.submit_form(cx)),
                )
                .border_color(th.accent)
                .child(keycap(&th, "↵")),
            );
        if kind == FormKind::InstallSkill {
            buttons = buttons
                .child(
                    self.button(
                        "form-check",
                        t("add.checkUpdates"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_manage(manage::check_request(), cx)
                        }),
                    )
                    .child(keycap(&th, "K")),
                )
                .child(
                    self.button(
                        "form-update-all",
                        t("add.updateAll"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.start_manage(manage::update_all_request(), cx)
                        }),
                    )
                    .child(keycap(&th, "A")),
                );
        }
        col.child(buttons)
            .child(
                div()
                    .pt(r(8.))
                    .text_size(r(11.5))
                    .text_color(th.fg(0.45))
                    .child(t("desktop.formHint")),
            )
            .into_any_element()
    }

    fn picker_sheet(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Overlay::Picker(picker) = &self.overlay else {
            return div().into_any_element();
        };
        let mut col = div().flex().flex_col().gap(r(4.));
        for (i, client) in picker.options.iter().enumerate() {
            let selected = i == picker.selected;
            let (action, id, choice) = (picker.action, picker.record_id.clone(), client.clone());
            col = col.child(
                div()
                    .id(SharedString::from(format!("pick-{client}")))
                    .flex()
                    .items_center()
                    .gap(r(8.))
                    .px(r(10.))
                    .py(r(7.))
                    .border_l_2()
                    .border_color(if selected {
                        th.accent
                    } else {
                        gpui::transparent_black()
                    })
                    .when(selected, |d| d.bg(th.selection))
                    .hover(|s| s.bg(th.fg(0.05)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.pick(action, &id, &choice, cx)
                    }))
                    .child(self.logo(client, 15.))
                    .child(client_label(client)),
            );
        }
        col.child(
            div()
                .pt(r(10.))
                .text_size(r(11.5))
                .text_color(th.fg(0.45))
                .child(t("desktop.pickHint")),
        )
        .into_any_element()
    }

    /// A diff line with the home folder shown as `~` wherever it appears
    /// (paths sit inside quoted TOML/JSON values, not at the start).
    fn tilde_everywhere(&self, line: &str) -> String {
        let home = self
            .inventory
            .as_ref()
            .map(|i| i.home.trim_end_matches('/').to_owned())
            .unwrap_or_default();
        if home.is_empty() {
            line.to_owned()
        } else {
            line.replace(&format!("{home}/"), "~/")
        }
    }

    fn plan_rows(&self, plan: &Plan) -> AnyElement {
        let th = self.theme;
        let short = |p: &str| {
            self.inventory
                .as_ref()
                .map_or_else(|| p.to_owned(), |i| i.short_path(p))
        };
        let row = |label: String, value: String, mono_accent: bool| {
            div()
                .flex()
                .gap(r(12.))
                .py(r(3.))
                .text_size(r(12.5))
                .child(
                    div()
                        .w(r(110.))
                        .flex_none()
                        .text_color(th.fg(0.55))
                        .child(label),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(mono_accent, |d| {
                            d.font_family(th.mono).text_color(th.accent)
                        })
                        .child(value),
                )
                .into_any_element()
        };
        let mut col =
            div()
                .flex()
                .flex_col()
                .child(row(t("desktop.planAction"), plan.action.clone(), false));
        if let Some(command) = plan.command_line() {
            col = col.child(row(t("desktop.planCommand"), short(&command), true));
            if let Some(c) = &plan.command {
                let env: Vec<String> = c.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
                if !env.is_empty() {
                    col = col.child(row("Env".into(), env.join(" "), false));
                }
            }
        }
        if let Some(link) = &plan.link {
            if link.operation == "remove" {
                col = col.child(row(
                    t("desktop.planRemoveLink"),
                    format!("{} → {}", short(&link.target), short(&link.source)),
                    true,
                ));
            } else {
                col = col.child(row(
                    t("desktop.planLink"),
                    format!("{} → {}", short(&link.source), short(&link.target)),
                    true,
                ));
            }
            if link.creates_parent {
                col = col.child(row(String::new(), t("desktop.planCreatesParent"), false));
            }
            if !link.undo.is_empty() {
                col = col.child(row(t("desktop.planUndo"), short(&link.undo), false));
            }
        }
        // A per-agent switch: the exact config edit, as the CLI planned it.
        for edit in &plan.edits {
            let file = if edit.creates {
                tf("desktop.plan.newFile", &[&short(&edit.path)])
            } else {
                short(&edit.path)
            };
            col = col.child(row(t("desktop.plan.file"), file, true));
            if let Some(backup) = edit.backup.as_deref().filter(|b| !b.is_empty()) {
                col = col.child(row(t("desktop.plan.backup"), short(backup), false));
            }
            let lines = edit
                .diff
                .iter()
                .filter(|l| !l.starts_with("--- ") && !l.starts_with("+++ "))
                .map(|l| {
                    let color = if l.starts_with('+') {
                        th.ok
                    } else if l.starts_with('-') {
                        th.urgent
                    } else if l.starts_with("@@") {
                        th.fg(0.45)
                    } else {
                        th.fg(0.75)
                    };
                    div()
                        .text_color(color)
                        .child(if l.is_empty() {
                            " ".to_owned()
                        } else {
                            self.tilde_everywhere(l)
                        })
                        .into_any_element()
                });
            col = col.child(
                div()
                    .mt(r(4.))
                    .mb(r(4.))
                    .p(r(8.))
                    .rounded(th.round(2.))
                    .bg(th.fg(0.05))
                    .border_1()
                    .border_color(th.fg(0.10))
                    .font_family(th.mono)
                    .text_size(r(11.5))
                    .flex()
                    .flex_col()
                    .children(lines),
            );
        }
        if let Some(undo) = plan.undo.as_deref().filter(|u| !u.is_empty()) {
            col = col.child(row(t("desktop.planUndo"), short(undo), false));
        }
        if let Some(dedupe) = &plan.dedupe {
            for (label, value, mono) in crate::dedupe::plan_rows(dedupe, &short) {
                col = col.child(row(label, value, mono));
            }
        }
        col = col.child(row(t("desktop.planWhy"), plan.explanation.clone(), false));
        col = col.child(row(
            t("desktop.planNetwork"),
            t(if plan.network() {
                "desktop.planNetworkYes"
            } else {
                "desktop.planNetworkNo"
            }),
            false,
        ));
        for note in &plan.notes {
            col = col.child(row(t("desktop.planNote"), short(note), false));
        }
        col.into_any_element()
    }

    fn manage_sheet(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Overlay::Manage(flow) = &self.overlay else {
            return div().into_any_element();
        };
        let phase = flow.job.phase();
        let spinner = self.spinner();
        let run_tone = if flow.request.destructive() {
            th.urgent
        } else {
            th.accent
        };
        let status_line = |text: String| {
            div()
                .flex()
                .items_center()
                .gap(r(8.))
                .child(div().text_color(th.accent).child(spinner))
                .child(text)
        };
        let mut col = div().flex().flex_col().gap(r(10.)).text_size(r(12.5));
        col = col.child(
            div()
                .text_color(th.fg(0.5))
                .text_size(r(11.5))
                .child(format!(
                    "$ loadglass manage {}",
                    flow.request
                        .args
                        .iter()
                        .map(|a| self
                            .inventory
                            .as_ref()
                            .map_or_else(|| a.clone(), |i| i.short_path(a)))
                        .collect::<Vec<_>>()
                        .join(" ")
                )),
        );
        match &phase {
            Phase::Planning => {
                col = col
                    .child(status_line(t("desktop.planning")))
                    .child(
                        div()
                            .text_color(th.fg(0.6))
                            .child(t("desktop.planningDetail")),
                    )
                    .child(div().flex().child(self.button(
                        "manage-stop",
                        t("desktop.cancel"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.stop_manage();
                            cx.notify();
                        }),
                    )));
            }
            Phase::PlanFailed(message) => {
                col = col
                    .child(
                        div()
                            .text_color(th.urgent)
                            .font_weight(th.strong)
                            .child(format!("! {}", t("desktop.planRefused"))),
                    )
                    .child(div().text_color(th.fg(0.85)).child(message.clone()))
                    .child(div().flex().child(self.button(
                        "manage-close",
                        t("desktop.close"),
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_overlay(window, cx)
                        }),
                    )));
            }
            Phase::Planned(plan) => {
                // A plugin's skills and MCP servers go with it: say so in
                // the reader's language before the Run button.
                let effect = (flow.request.args.first().map(String::as_str) == Some("plugin")
                    && flow.request.args.get(1).map(String::as_str) == Some("remove"))
                .then(|| self.selected_record())
                .flatten()
                .filter(|r| flow.request.args.get(2) == Some(&r.name))
                .map(manage::plugin_remove_effect)
                .filter(|e| !e.is_empty());
                col = col
                    .child(div().font_weight(th.strong).child(t("desktop.planDryRun")))
                    .when_some(effect, |d, effect| {
                        d.child(
                            div()
                                .flex()
                                .gap(r(8.))
                                .text_color(th.warning)
                                .child("!")
                                .child(effect),
                        )
                    })
                    .child(self.plan_rows(plan))
                    .child(
                        div()
                            .flex()
                            .gap(r(8.))
                            .pt(r(6.))
                            .child(
                                self.button(
                                    "manage-run",
                                    if plan
                                        .dedupe
                                        .as_ref()
                                        .is_some_and(|d| d.operation == "dedupe")
                                    {
                                        t("desktop.dedupeRun")
                                    } else {
                                        t("desktop.run")
                                    },
                                    cx.listener(|this, _: &ClickEvent, _, cx| {
                                        this.confirm_manage(cx)
                                    }),
                                )
                                // Removing anything is drawn as destructive.
                                .border_color(run_tone)
                                .text_color(run_tone)
                                .font_weight(th.strong)
                                .child(keycap(&th, "↵")),
                            )
                            .child(
                                self.button(
                                    "manage-cancel",
                                    t("desktop.cancel"),
                                    cx.listener(|this, _: &ClickEvent, window, cx| {
                                        this.close_overlay(window, cx)
                                    }),
                                )
                                .child(keycap(&th, "Esc")),
                            ),
                    );
            }
            Phase::Running { step, detail } => {
                let (number, total) = runner::step_position(step, flow.link_only);
                let label = t(&format!("desktop.step.{step}"));
                let elapsed = flow.job.started.elapsed().as_secs();
                col = col
                    .child(status_line(format!(
                        "{} · {elapsed} s",
                        tf(
                            "desktop.step",
                            &[&number.to_string(), &total.to_string(), &label],
                        )
                    )))
                    .child(bar(&th, 400., (number as f32 - 0.5) / total as f32))
                    .when(!detail.is_empty(), |d| {
                        d.child(
                            div()
                                .text_color(th.fg(0.6))
                                .overflow_hidden()
                                .line_clamp(2)
                                .child(
                                    self.inventory
                                        .as_ref()
                                        .map_or_else(|| detail.clone(), |i| i.short_path(detail)),
                                ),
                        )
                    })
                    .child(div().flex().child(self.button(
                        "manage-stop",
                        t("desktop.stop"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.stop_manage();
                            cx.notify();
                        }),
                    )));
            }
            Phase::Finished(finish) => {
                col = col.child(self.finish_view(&flow.request.label, finish, cx));
            }
        }
        col.into_any_element()
    }

    fn finish_view(&self, label: &str, finish: &Finish, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (glyph, color, key) = match finish.status {
            Status::Done => ("✓", th.ok, "desktop.resultDone"),
            Status::Partial => ("◐", th.warning, "desktop.resultPartial"),
            Status::Failed => ("!", th.urgent, "desktop.resultFailed"),
            Status::Cancelled => ("■", th.warning, "desktop.resultCancelled"),
        };
        let short = |p: &str| {
            self.inventory
                .as_ref()
                .map_or_else(|| p.to_owned(), |i| i.short_path(p))
        };
        let mut col = div().flex().flex_col().gap(r(8.)).child(
            div()
                .flex()
                .gap(r(8.))
                .text_color(color)
                .font_weight(th.strong)
                .child(glyph)
                .child(tf(key, &[label])),
        );
        if !finish.message.is_empty() {
            let message = match finish.exit_code {
                Some(code) if finish.status != Status::Done => {
                    format!("{} (exit {code})", short(&finish.message))
                }
                _ => short(&finish.message),
            };
            col = col.child(div().text_color(th.fg(0.85)).child(message));
        }
        if let Some(summary) = &finish.summary {
            col = col.child(div().text_color(th.fg(0.7)).child(tf(
                "desktop.diffSummary",
                &[
                    &summary.added.to_string(),
                    &summary.removed.to_string(),
                    &summary.changed.to_string(),
                ],
            )));
        }
        if !finish.tail.is_empty() {
            col = col
                .child(div().text_color(th.fg(0.55)).child(t("desktop.lastLines")))
                .child(
                    div()
                        .p(r(8.))
                        .rounded(th.round(2.))
                        .bg(th.fg(0.05))
                        .text_size(r(11.5))
                        .flex()
                        .flex_col()
                        .children(finish.tail.iter().map(|l| short(l).into_any_element())),
                );
        }
        let rescanning = self.job.is_some();
        col.child(
            div()
                .flex()
                .items_center()
                .gap(r(10.))
                .pt(r(6.))
                .child(
                    self.button(
                        "manage-close",
                        t("desktop.close"),
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_overlay(window, cx)
                        }),
                    )
                    .child(keycap(&th, "↵")),
                )
                .when(rescanning, |d| {
                    d.child(div().text_color(th.accent).child(self.spinner()))
                        .child(div().text_color(th.fg(0.6)).child(t("footer.scanning")))
                }),
        )
        .into_any_element()
    }
}

/// Native names for the language chips.
fn language_name(code: &str) -> String {
    match code {
        "en" => "English",
        "de" => "Deutsch",
        "es" => "Español",
        "fr" => "Français",
        "it" => "Italiano",
        "ja" => "日本語",
        "ko" => "한국어",
        "pt-BR" => "Português (Brasil)",
        "zh-CN" => "简体中文",
        other => other,
    }
    .to_owned()
}
