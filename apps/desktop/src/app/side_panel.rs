//! The side panel, and the plugin contents list that opens things in it.
//!
//! The side panel is one generic pane with a title, a ✕ and a body. Where it
//! goes is `layout::panes`: a third column beside the inspector when the
//! window is wide, the inspector's place in two columns, the whole width in
//! one; ✕ and Esc go back one step. Its API is [`InventoryApp::open_side`],
//! [`InventoryApp::side_title`] and [`InventoryApp::close_side`]; what it can
//! show is [`SideContent`]: one of a plugin's skills or MCP servers, or the
//! skill reader (`reader_pane.rs`, #130), opened by [`SideAction::Read`],
//! the inspector's Read button or Space.

use super::widgets::{Tone, badge};
use super::*;

/// What the side panel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SideContent {
    /// A record's details, by id: one of a plugin's skills or MCP servers.
    Record(String),
    /// A skill's files in the reader, by record id.
    Reader(String),
}

/// Where ↑ ↓ go in the main view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeysIn {
    /// The list of records.
    List,
    /// The selected plugin's contents list, in the inspector.
    Contents,
}

/// What a record in the side panel offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SideAction {
    /// Open the skill in the reader, in this same slot (#130).
    Read,
    /// Go to the record in its own tab.
    ShowInList,
}

/// The actions for a record in the side panel, in order.
pub fn side_actions(rec: &Record) -> Vec<SideAction> {
    let mut actions = Vec::new();
    if rec.kind == Kind::Skill {
        actions.push(SideAction::Read);
    }
    actions.push(SideAction::ShowInList);
    actions
}

/// The contents list's scroll child for a cursor: the list has a section
/// header before the skills and another before the MCP servers.
fn contents_child(cursor: usize, skills: usize) -> usize {
    if skills == 0 || cursor < skills {
        cursor + 1
    } else {
        cursor + 2
    }
}

/// The contents list stops growing here and scrolls.
const CONTENTS_MAX: f32 = 264.;
/// One entry in the contents list.
const CONTENTS_ROW: f32 = 32.;

impl InventoryApp {
    // ----------------------------------------------------------------- API

    /// Shows `content` in the side panel, replacing what it showed.
    pub(super) fn open_side(&mut self, content: SideContent, cx: &mut Context<Self>) {
        if matches!(content, SideContent::Record(_)) {
            self.reader = None;
        }
        self.side = Some(content);
        cx.notify();
    }

    /// Closes the side panel: back to the inspector (or, wide, to two
    /// panes).
    /// From the reader: back to the plugin entry it was opened from, if
    /// any.
    pub(super) fn close_side(&mut self, cx: &mut Context<Self>) {
        self.side = match self.side.take() {
            Some(SideContent::Reader(_)) => self.reader.take().and_then(|r| r.back),
            _ => None,
        };
        cx.notify();
    }

    /// The side panel's title, or `None` when it has nothing to show (also
    /// when what it showed is gone after a rescan).
    pub(super) fn side_title(&self) -> Option<String> {
        match self.side.as_ref()? {
            SideContent::Record(id) | SideContent::Reader(id) => {
                self.record_by_id(id).map(|r| r.name.clone())
            }
        }
    }

    pub(super) fn side_open(&self) -> bool {
        self.side_title().is_some()
    }

    // ------------------------------------------------------ contents focus

    /// Back to the list: the contents cursor resets and the side panel
    /// closes. Called whenever another record is selected.
    pub(super) fn leave_contents(&mut self) {
        self.keys_in = KeysIn::List;
        self.contents_cursor = 0;
        self.side = None;
        self.reader = None;
    }

    /// The selected plugin's skills, then its MCP servers.
    fn contents(&self) -> Vec<&Record> {
        self.selected_record()
            .map(|rec| self.plugin_children(rec))
            .unwrap_or_default()
    }

    /// Puts the cursor on entry `index`; with `open`, or while the side
    /// panel is open, shows it there too.
    fn point_contents(&mut self, index: usize, open: bool, cx: &mut Context<Self>) {
        let contents = self.contents();
        let Some(last) = contents.len().checked_sub(1) else {
            return;
        };
        let index = index.min(last);
        let id = contents[index].id.clone();
        let skills = contents.iter().filter(|c| c.kind == Kind::Skill).count();
        let is_skill = contents[index].kind == Kind::Skill;
        self.keys_in = KeysIn::Contents;
        self.contents_cursor = index;
        self.contents_scroll
            .scroll_to_item(contents_child(index, skills));
        let reading = self.reader_showing();
        if reading && is_skill {
            // The reader stays open and moves to this skill.
            self.open_reader(&id, Some(SideContent::Record(id.clone())), cx);
        } else if open || self.side.is_some() {
            self.reader = None;
            self.open_side(SideContent::Record(id), cx);
        }
        cx.notify();
    }

    /// Keys while the selected plugin has contents: → or Enter moves into
    /// the list (Enter again opens the entry), ↑ ↓ move in it, Esc or ←
    /// closes the side panel, then goes back to the list. True when
    /// handled.
    pub(super) fn contents_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if self.contents().is_empty() {
            return false;
        }
        if self.keys_in == KeysIn::List {
            // One column with the list showing: the inspector is not on
            // screen yet (Enter opens it first).
            let hidden = self.columns.single() && !self.detail_open;
            if self.filter.kind == Kind::Plugin && !hidden && matches!(key, "right" | "enter") {
                self.point_contents(0, false, cx);
                return true;
            }
            return false;
        }
        let cursor = self.contents_cursor;
        match key {
            "down" | "j" => self.point_contents(cursor + 1, false, cx),
            "up" | "k" => self.point_contents(cursor.saturating_sub(1), false, cx),
            "home" | "g" => self.point_contents(0, false, cx),
            "end" | "G" => self.point_contents(usize::MAX, false, cx),
            "enter" | "right" | "l" => self.point_contents(cursor, true, cx),
            "escape" | "left" | "h" => {
                if self.side_open() {
                    self.close_side(cx);
                } else {
                    self.keys_in = KeysIn::List;
                    cx.notify();
                }
            }
            _ => return false,
        }
        true
    }

    // -------------------------------------------------- the contents list

    /// The inspector's list of what a plugin brings: "Skills" and "MCP
    /// servers" sections, at most [`CONTENTS_MAX`] tall, then it scrolls.
    pub(super) fn plugin_contents(
        &self,
        rec: &Record,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let th = self.theme;
        let children = self.plugin_children(rec);
        if children.is_empty() {
            return None;
        }
        let skills = children.iter().filter(|c| c.kind == Kind::Skill).count();
        let mcps = children.len() - skills;
        let open_id = self.side.as_ref().map(|content| match content {
            SideContent::Record(id) | SideContent::Reader(id) => id.as_str(),
        });
        let section = |label: String, count: usize| {
            // Inset like an entry's icon (the list's 4 px + the entry's 8).
            div()
                .h(r(26.))
                .px(r(8.))
                .flex()
                .items_end()
                .pb(r(4.))
                .gap(r(6.))
                .text_size(r(11.))
                .font_weight(th.strong)
                .text_color(th.fg(0.5))
                .child(label.to_uppercase())
                .child(div().text_color(th.fg(0.35)).child(count.to_string()))
                .into_any_element()
        };
        let mut list = div()
            .id("plugin-contents")
            .w_full()
            .track_scroll(&self.contents_scroll)
            .max_h(r(CONTENTS_MAX))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p(r(4.));
        for (index, child) in children.iter().enumerate() {
            if index == 0 && skills > 0 {
                list = list.child(section(Kind::Skill.tab_label(), skills));
            }
            if index == skills {
                list = list.child(section(t("desktop.contents.mcps"), mcps));
            }
            let cursor = self.keys_in == KeysIn::Contents && self.contents_cursor == index;
            let open = open_id == Some(child.id.as_str());
            let icon = if child.kind == Kind::Skill {
                logos::SKILL
            } else {
                logos::MCP
            };
            list = list.child(
                div()
                    .id(SharedString::from(format!("content-{index}")))
                    .flex_none()
                    .w_full()
                    .h(r(CONTENTS_ROW))
                    .px(r(8.))
                    .flex()
                    .items_center()
                    .gap(r(9.))
                    .rounded(th.round(2.))
                    .when(open || cursor, |d| d.bg(th.selection))
                    .when(!child.is_active(), |d| d.opacity(0.6))
                    .hover(|s| s.bg(th.fg(0.05)))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.point_contents(index, true, cx)
                    }))
                    .child(
                        gpui::svg()
                            .path(icon)
                            .size(r(14.))
                            .flex_none()
                            .text_color(if open { th.accent } else { th.fg(0.55) }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .line_clamp(1)
                            .text_ellipsis()
                            .text_size(r(13.))
                            .child(child.name.clone()),
                    )
                    .child(
                        gpui::svg()
                            .path(logos::CHEVRON)
                            .size(r(12.))
                            .flex_none()
                            .text_color(if open || cursor {
                                th.fg(0.7)
                            } else {
                                th.fg(0.3)
                            }),
                    ),
            );
        }
        Some(
            div()
                .pt(r(16.))
                .flex()
                .flex_col()
                .gap(r(6.))
                .child(
                    div()
                        .text_size(r(12.5))
                        .text_color(th.fg(0.55))
                        .child(t("desktop.contents")),
                )
                .child(
                    // A flex column, so the scrolling list stretches to
                    // its width (a block parent lets it shrink to fit).
                    div()
                        .flex()
                        .flex_col()
                        .rounded(th.round(3.))
                        .border_1()
                        .border_color(th.fg(0.12))
                        .child(list),
                )
                .children(self.plugin_notes(rec))
                .into_any_element(),
        )
    }

    // ------------------------------------------------------ the side pane

    /// The side panel: its title and ✕, then the body for its content.
    pub(super) fn side_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (Some(title), Some(content)) = (self.side_title(), self.side.clone()) else {
            return div().into_any_element();
        };
        let body = match &content {
            SideContent::Record(id) => match self.record_by_id(id) {
                Some(rec) => self.side_record(rec, cx),
                None => div().into_any_element(),
            },
            SideContent::Reader(_) => return self.reader_pane(title, cx),
        };
        // One column that never shrinks (see `inspector`).
        self.pane_frame("side-panel")
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(r(12.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .pt(r(3.))
                                    .text_size(r(if th.cards { 19. } else { 17. }))
                                    .font_weight(th.strong)
                                    .child(title),
                            )
                            .child(self.close_button(
                                "close-side",
                                |this, cx| this.close_side(cx),
                                cx,
                            )),
                    )
                    .child(body),
            )
            .into_any_element()
    }

    /// A plugin's skill or MCP server: what it is, what it says, where it
    /// lives, and the way to its own entry.
    fn side_record(&self, rec: &Record, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Some(inv) = &self.inventory else {
            return div().into_any_element();
        };
        let mut subtitle = self.subtitle(rec);
        if let Some(plugin) = self.plugin_of(rec) {
            subtitle = format!("{subtitle} · {}", plugin.name);
        }
        let mut col = div().flex().flex_col().child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(r(10.))
                .pt(r(4.))
                .text_size(r(12.5))
                .child(div().text_color(th.fg(0.6)).child(subtitle))
                .children(self.state_badge(rec))
                .when(rec.has_secret_risk, |d| {
                    d.child(badge(&th, Tone::Warn, t("desktop.secretBadge")))
                }),
        );
        if !rec.summary.is_empty() && rec.kind != Kind::Mcp {
            col = col.child(
                div()
                    .pt(r(12.))
                    .text_size(r(13.5))
                    .line_height(r(21.))
                    .child(rec.summary.clone()),
            );
        }
        let mut actions = div().flex().flex_wrap().gap(r(8.)).pt(r(14.));
        for action in side_actions(rec) {
            let id = rec.id.clone();
            actions = actions.child(match action {
                // The reader, in this same slot; ✕ comes back here.
                SideAction::Read => self
                    .button(
                        "side-read",
                        t("desktop.reader.read"),
                        cx.listener(move |this, _: &ClickEvent, _, cx| {
                            let back = Some(SideContent::Record(id.clone()));
                            this.open_reader(&id, back, cx)
                        }),
                    )
                    .children(self.hint("Space"))
                    .into_any_element(),
                SideAction::ShowInList => self
                    .button(
                        "side-show",
                        t("desktop.side.showInList"),
                        cx.listener(move |this, _: &ClickEvent, _, cx| this.jump_to(&id, cx)),
                    )
                    .into_any_element(),
            });
        }
        col = col.child(actions);
        let mut rows = div().flex().flex_col().pt(r(12.));
        if rec.kind == Kind::Mcp {
            if !rec.endpoint.is_empty() {
                let label = t(if rec.transport == "stdio" {
                    "desktop.mcp.command"
                } else {
                    "desktop.mcp.url"
                });
                rows = rows.child(self.field(
                    &label,
                    self.copy_line("side-endpoint", inv.short_path(&rec.endpoint), cx),
                ));
            }
            if !rec.environment_keys.is_empty() {
                rows = rows.child(self.field(&t("detail.envKeys"), self.env_keys(rec, cx)));
            }
        }
        if let (Some(always), Some(full)) = (rec.always_on_tokens, rec.full_tokens) {
            rows = rows.child(self.field(
                &t("detail.context"),
                tf(
                    "detail.contextValue",
                    &[&always.to_string(), &full.to_string()],
                ),
            ));
        }
        if !rec.path.is_empty() {
            rows = rows.child(self.field(
                &t("desktop.location"),
                self.copy_line("side-location", inv.short_path(&rec.path), cx),
            ));
        }
        col.child(rows).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_cursor_skips_the_section_headers() {
        // Skills header, 2 skills, MCP header, 1 server.
        assert_eq!(contents_child(0, 2), 1);
        assert_eq!(contents_child(1, 2), 2);
        assert_eq!(contents_child(2, 2), 4);
        // Only MCP servers: one header.
        assert_eq!(contents_child(0, 0), 1);
    }

    #[test]
    fn skills_offer_read() {
        let inv = Inventory::from_snapshot(&crate::fixture::snapshot("partial"));
        let skill = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Skill)
            .expect("skill");
        assert_eq!(
            side_actions(skill),
            [SideAction::Read, SideAction::ShowInList]
        );
        let mcp = inv
            .records
            .iter()
            .find(|r| r.kind == Kind::Mcp)
            .expect("mcp");
        assert_eq!(side_actions(mcp), [SideAction::ShowInList]);
    }
}
