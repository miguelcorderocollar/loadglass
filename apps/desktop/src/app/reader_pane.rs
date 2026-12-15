//! The skill reader pane (#130): a skill's files in the side panel's slot.
//!
//! **Read** (or Space) opens the selected skill on `SKILL.md`; ✕ or Esc
//! closes it. `t` shows or hides the file tree (a picker in the header when
//! the window is one column), `[` / `]` step through the files, `m` flips
//! Markdown between rendered and source, and ↑ ↓ in the list move the reader
//! to the newly selected skill. Opening and reading run off the UI thread;
//! the pane shows a spinner and the file name meanwhile, and a failure says
//! what went wrong with Retry and Open folder.
//!
//! The logic without a window (folder choice, Markdown, links, masking) is
//! in `crate::reader`; the core reader owns confinement and limits.

use super::side_panel::SideContent;
use super::*;
use crate::reader::{self as logic, BlockKind, Inline, Loaded, Opened};
use gpui::{
    FontStyle, FontWeight, HighlightStyle, InteractiveText, ListHorizontalSizingBehavior,
    ObjectFit, ScrollHandle, StyledImage, StyledText, UnderlineStyle, UniformListScrollHandle,
    relative, uniform_list,
};
use inventory_core::reader::{
    EntryKind, FileContent, MAX_FILE_BYTES, MAX_TEXT_BYTES, ReaderError, SKILL_FILE, TokenClass,
};
use std::collections::BTreeSet;
use std::ops::Range;

/// How the file tree shows, from the window width and the `t` toggle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeMode {
    /// A rail beside the file.
    Rail,
    /// Hidden (`t`).
    Hidden,
    /// One column: a file picker in the reader's header.
    Picker,
}

/// `show_tree` is the `t` choice, if any: without one, the rail shows only
/// when the window is wide (in two columns the reader is too narrow for it).
pub fn tree_mode(columns: Columns, show_tree: Option<bool>) -> TreeMode {
    if columns.single() {
        TreeMode::Picker
    } else if show_tree.unwrap_or(columns == Columns::Wide) {
        TreeMode::Rail
    } else {
        TreeMode::Hidden
    }
}

/// Where the reader is.
#[derive(Clone)]
enum State {
    /// Opening the folder and `SKILL.md`.
    Opening,
    /// Reading another file.
    Loading,
    Ready(Arc<Loaded>),
    Failed(ReaderError),
}

pub struct Reader {
    /// The skill record shown.
    pub record_id: String,
    /// What ✕ goes back to: the plugin entry it was opened from, or
    /// nothing (the inspector).
    pub back: Option<SideContent>,
    opened: Option<Arc<Opened>>,
    /// The file shown, relative to the skill folder.
    path: String,
    state: State,
    /// Bumped on every load; a late answer for an older one is dropped.
    generation: u64,
    /// Markdown as source instead of rendered (`m`).
    source: bool,
    /// Secrets shown in a source view, as (line, span).
    revealed: BTreeSet<(usize, usize)>,
    /// Secrets shown in rendered Markdown (all or none).
    reveal_all: bool,
    /// One column: the file picker is open over the file.
    picker_open: bool,
    code_scroll: UniformListScrollHandle,
    tree_scroll: UniformListScrollHandle,
    doc_scroll: ScrollHandle,
}

impl Reader {
    fn new(record_id: String, back: Option<SideContent>) -> Self {
        Reader {
            record_id,
            back,
            opened: None,
            path: SKILL_FILE.to_owned(),
            state: State::Opening,
            generation: 0,
            source: false,
            revealed: BTreeSet::new(),
            reveal_all: false,
            picker_open: false,
            code_scroll: UniformListScrollHandle::new(),
            tree_scroll: UniformListScrollHandle::new(),
            doc_scroll: ScrollHandle::new(),
        }
    }

    /// Starts a new load of `path`: forgets the shown secrets and scroll.
    fn begin(&mut self, path: String, state: State) -> u64 {
        self.generation += 1;
        self.path = path;
        self.state = state;
        self.revealed.clear();
        self.reveal_all = false;
        self.picker_open = false;
        self.code_scroll = UniformListScrollHandle::new();
        self.doc_scroll = ScrollHandle::new();
        self.generation
    }

    fn loaded(&self) -> Option<&Arc<Loaded>> {
        match &self.state {
            State::Ready(loaded) => Some(loaded),
            _ => None,
        }
    }

    fn is_markdown(&self) -> bool {
        self.loaded().is_some_and(|l| l.markdown.is_some())
    }
}

/// Line height in the code view.
const CODE_LINE: f32 = 20.;
/// One entry in the file tree.
const TREE_ROW: f32 = 26.;
const RAIL_WIDTH: f32 = 210.;

impl InventoryApp {
    // ----------------------------------------------------------- opening

    /// Whether the side panel shows the reader.
    pub(super) fn reader_showing(&self) -> bool {
        matches!(self.side, Some(SideContent::Reader(_))) && self.side_open()
    }

    /// The skill Space would open: the plugin entry under the cursor, or
    /// the selected record.
    fn focused_skill(&self) -> Option<&Record> {
        let rec = if self.keys_in == super::side_panel::KeysIn::Contents {
            self.selected_record()
                .map(|r| self.plugin_children(r))
                .and_then(|c| c.get(self.contents_cursor).copied())
        } else {
            self.selected_record()
        }?;
        (rec.kind == Kind::Skill).then_some(rec)
    }

    /// Opens the reader on `id` (a skill), on `SKILL.md`. `back` is what ✕
    /// returns to.
    pub(super) fn open_reader(
        &mut self,
        id: &str,
        back: Option<SideContent>,
        cx: &mut Context<Self>,
    ) {
        let Some(rec) = self.record_by_id(id).filter(|r| r.kind == Kind::Skill) else {
            return;
        };
        let folder = logic::skill_folder(rec);
        let id = rec.id.clone();
        if self
            .reader
            .as_ref()
            .is_some_and(|r| r.record_id == id && r.back == back)
            && self.reader_showing()
        {
            return;
        }
        self.reader = Some(Reader::new(id.clone(), back));
        self.side = Some(SideContent::Reader(id));
        self.start_open(folder, cx);
        cx.notify();
    }

    /// Opens the folder and `SKILL.md` off the UI thread.
    fn start_open(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        let home = self
            .inventory
            .as_ref()
            .map(|inv| inv.home.clone())
            .filter(|h| !h.is_empty())
            .map(PathBuf::from);
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        reader.opened = None;
        let generation = reader.begin(SKILL_FILE.to_owned(), State::Opening);
        let Some(folder) = folder else {
            reader.state = State::Failed(ReaderError::NotFound {
                path: reader.record_id.clone(),
            });
            return;
        };
        let task = cx.background_executor().spawn(async move {
            let opened = logic::open(&folder, home.as_deref())?;
            let file = logic::read(&opened.folder, SKILL_FILE);
            Ok::<_, ReaderError>((opened, file))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(reader) = this.reader.as_mut().filter(|r| r.generation == generation)
                else {
                    return;
                };
                match result {
                    Ok((opened, file)) => {
                        reader.opened = Some(Arc::new(opened));
                        reader.state = match file {
                            Ok(loaded) => State::Ready(Arc::new(loaded)),
                            Err(error) => State::Failed(error),
                        };
                    }
                    Err(error) => reader.state = State::Failed(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows another file of the open skill.
    pub(super) fn reader_go(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(reader) = self.reader.as_mut() else {
            return;
        };
        let Some(opened) = reader.opened.clone() else {
            return;
        };
        let generation = reader.begin(path.clone(), State::Loading);
        let task = cx
            .background_executor()
            .spawn(async move { logic::read(&opened.folder, &path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(reader) = this.reader.as_mut().filter(|r| r.generation == generation)
                else {
                    return;
                };
                reader.state = match result {
                    Ok(loaded) => State::Ready(Arc::new(loaded)),
                    Err(error) => State::Failed(error),
                };
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn reader_retry(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else { return };
        if reader.opened.is_some() {
            let path = reader.path.clone();
            self.reader_go(path, cx);
        } else {
            let folder = self
                .record_by_id(&reader.record_id)
                .and_then(logic::skill_folder);
            self.start_open(folder, cx);
        }
        cx.notify();
    }

    fn reader_step(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else { return };
        let Some(opened) = &reader.opened else { return };
        if let Some(path) = logic::step_file(&opened.tree, &reader.path, step) {
            self.reader_go(path, cx);
        }
    }

    /// A link in a file: another file in the reader, or the browser.
    fn reader_link(&mut self, href: &str, cx: &mut Context<Self>) {
        let Some(current) = self.reader.as_ref().map(|r| r.path.clone()) else {
            return;
        };
        match logic::resolve_link(&current, href) {
            logic::LinkTarget::External(url) => cx.open_url(&url),
            logic::LinkTarget::File(path) => self.reader_go(path, cx),
            logic::LinkTarget::Ignore => {}
        }
    }

    /// The skill folder (or, for a file, its real path).
    fn reader_path(&self, file: bool) -> Option<PathBuf> {
        let reader = self.reader.as_ref()?;
        match &reader.opened {
            Some(opened) if file => Some(opened.folder.root().join(&reader.path)),
            Some(opened) => Some(opened.folder.root().to_path_buf()),
            None => self
                .record_by_id(&reader.record_id)
                .and_then(logic::skill_folder),
        }
    }

    /// Hands a path to the system opener off the UI thread.
    fn reader_open_with_system(&mut self, path: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(path) = path.filter(|p| p.exists()) else {
            return self.show_toast(t("action.pathMissing"), Tone::Bad, cx);
        };
        let done = if path.is_dir() {
            t("action.openedFolder")
        } else {
            t("desktop.openedFile")
        };
        let task = cx
            .background_executor()
            .spawn(async move { open_with_system(&path) });
        cx.spawn(async move |this, cx| {
            let ok = task.await;
            let _ = this.update(cx, |this, cx| {
                if ok {
                    this.show_toast(done, Tone::Good, cx);
                } else {
                    this.show_toast(t("action.openFailed"), Tone::Bad, cx);
                }
            });
        })
        .detach();
    }

    /// The folder holding the shown file (Reveal).
    fn reader_reveal(&mut self, cx: &mut Context<Self>) {
        let folder = self
            .reader_path(true)
            .and_then(|p| p.parent().map(Path::to_path_buf));
        self.reader_open_with_system(folder, cx);
    }

    fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        if self.columns.single() {
            if let Some(reader) = self.reader.as_mut() {
                reader.picker_open = !reader.picker_open;
            }
        } else {
            let shown = tree_mode(self.columns, self.reader_tree) == TreeMode::Rail;
            self.reader_tree = Some(!shown);
        }
        cx.notify();
    }

    fn toggle_source(&mut self, cx: &mut Context<Self>) {
        if let Some(reader) = self.reader.as_mut().filter(|r| r.is_markdown()) {
            reader.source = !reader.source;
            cx.notify();
        }
    }

    /// The reader's keys. Space opens (or closes) it from anywhere in the
    /// main view; the rest only while it shows. True when handled.
    pub(super) fn reader_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if key == "space" {
            if self.reader_showing() {
                self.close_side(cx);
            } else if let Some(id) = self.focused_skill().map(|r| r.id.clone()) {
                let back = (self.keys_in == super::side_panel::KeysIn::Contents)
                    .then(|| SideContent::Record(id.clone()));
                self.open_reader(&id, back, cx);
            }
            return true;
        }
        if !self.reader_showing() {
            return false;
        }
        match key {
            "t" => self.toggle_tree(cx),
            "m" => self.toggle_source(cx),
            "[" => self.reader_step(-1, cx),
            "]" => self.reader_step(1, cx),
            "escape" if self.reader.as_ref().is_some_and(|r| r.picker_open) => {
                if let Some(reader) = self.reader.as_mut() {
                    reader.picker_open = false;
                }
            }
            _ => return false,
        }
        true
    }

    /// After ↑ ↓ moved the list: a reader opened from the inspector follows
    /// the newly selected skill (and closes on anything else).
    pub(super) fn reader_follow(&mut self, was_open: bool, cx: &mut Context<Self>) {
        if !was_open {
            return;
        }
        if let Some(id) = self
            .selected_record()
            .filter(|r| r.kind == Kind::Skill)
            .map(|r| r.id.clone())
        {
            self.open_reader(&id, None, cx);
        }
    }

    /// True while a reader opened from the inspector shows (it follows the
    /// list).
    pub(super) fn reader_follows_list(&self) -> bool {
        self.reader_showing() && self.reader.as_ref().is_some_and(|r| r.back.is_none())
    }

    // ---------------------------------------------------------- rendering

    /// The reader in the side panel's slot: title and ✕, the file bar, then
    /// the tree and the file.
    pub(super) fn reader_pane(&self, title: String, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let Some(reader) = &self.reader else {
            return div().into_any_element();
        };
        let mode = tree_mode(self.columns, self.reader_tree);
        let header = div()
            .flex()
            .flex_none()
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
            .child(self.close_button("close-reader", |this, cx| this.close_side(cx), cx));
        let body: AnyElement = if mode == TreeMode::Picker && reader.picker_open {
            self.tree_list(reader, cx)
        } else {
            let file = self.file_view(reader, cx);
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .gap(r(12.))
                .when(mode == TreeMode::Rail && reader.opened.is_some(), |d| {
                    d.child(
                        div()
                            .w(r(RAIL_WIDTH))
                            .flex_none()
                            .h_full()
                            .flex()
                            .flex_col()
                            .pr(r(8.))
                            .border_r_1()
                            .border_color(th.fg(0.12))
                            .child(self.tree_list(reader, cx)),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .flex_col()
                        .child(file),
                )
                .into_any_element()
        };
        div()
            .id("reader")
            .size_full()
            .flex()
            .flex_col()
            .gap(r(10.))
            .when(th.cards, |d| {
                d.bg(th.panel)
                    .rounded(th.round(4.))
                    .border_1()
                    .border_color(th.border())
                    .px(th.space(20.))
                    .py(th.space(16.))
            })
            .child(header)
            .child(self.file_bar(reader, mode, cx))
            .children(self.notices(reader, cx))
            .child(body)
            .into_any_element()
    }

    /// The tree toggle (or picker), the file's path, ‹ ›, and the
    /// Rendered / Source switch for Markdown.
    fn file_bar(&self, reader: &Reader, mode: TreeMode, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let small = |id: &'static str, label: String, active: bool| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .gap(r(5.))
                .h(r(26.))
                .px(r(9.))
                .rounded(th.round(2.))
                .border_1()
                .border_color(th.fg(0.22))
                .text_size(r(12.))
                .cursor_pointer()
                .when(active, |d| d.bg(th.surface))
                .hover(|s| s.bg(th.fg(0.07)).border_color(th.fg(0.5)))
                .child(label)
        };
        let tree_button = match mode {
            TreeMode::Picker => small(
                "reader-picker",
                format!("{} ▾", file_name(&reader.path)),
                reader.picker_open,
            )
            .font_family(th.mono)
            .max_w(relative(0.6))
            .overflow_hidden(),
            _ => small(
                "reader-tree",
                t("desktop.reader.files"),
                mode == TreeMode::Rail,
            ),
        }
        .tooltip(widgets::tip(
            format!("{} · t", t("desktop.key.readerTree")),
            th,
        ))
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_tree(cx)))
        .children(self.hint("t"));
        let can_step = reader.opened.is_some();
        let arrow = |id: &'static str, glyph: &str, tip: String, step: isize| {
            div()
                .id(id)
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(r(26.))
                .rounded(th.round(2.))
                .border_1()
                .border_color(th.fg(0.22))
                .text_color(th.fg(0.8))
                .when(!can_step, |d| d.opacity(0.4))
                .cursor_pointer()
                .hover(|s| s.bg(th.fg(0.07)))
                .tooltip(widgets::tip(tip, th))
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.reader_step(step, cx)),
                )
                .child(glyph.to_owned())
        };
        let mut bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(r(8.))
            .child(tree_button);
        if mode != TreeMode::Picker {
            bar = bar.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .font_family(th.mono)
                    .text_size(r(12.))
                    .text_color(th.fg(0.6))
                    .child(reader.path.clone()),
            );
        } else {
            bar = bar.child(div().flex_1());
        }
        bar = bar
            .child(arrow(
                "reader-prev",
                "‹",
                format!("{} · [", t("desktop.reader.prev")),
                -1,
            ))
            .child(arrow(
                "reader-next",
                "›",
                format!("{} · ]", t("desktop.reader.next")),
                1,
            ));
        if reader.is_markdown() {
            bar = bar.child(
                small("reader-source", t("desktop.reader.source"), reader.source)
                    .tooltip(widgets::tip(
                        format!("{} · m", t("desktop.key.readerSource")),
                        th,
                    ))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_source(cx)))
                    .children(self.hint("m")),
            );
        }
        bar.into_any_element()
    }

    /// Lines above the file: truncation (with Open in editor) and secrets.
    fn notices(&self, reader: &Reader, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let th = self.theme;
        let Some(loaded) = reader.loaded() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let note = || {
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap(r(8.))
                .px(r(10.))
                .py(r(6.))
                .rounded(th.round(2.))
                .bg(th.fg(0.05))
                .text_size(r(12.))
                .text_color(th.fg(0.7))
        };
        let link = |id: &'static str, label: String| {
            div()
                .id(id)
                .text_color(th.accent)
                .cursor_pointer()
                .hover(|s| s.underline())
                .child(label)
        };
        if let Some(text) = loaded.text() {
            if text.truncated {
                out.push(
                    note()
                        .child(tf(
                            "desktop.reader.truncated",
                            &[
                                &logic::human_size(MAX_TEXT_BYTES),
                                &logic::human_size(loaded.file.size),
                            ],
                        ))
                        .child(
                            link("reader-editor", t("desktop.reader.openInEditor")).on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    let file = this.reader_path(true);
                                    this.reader_open_with_system(file, cx)
                                }),
                            ),
                        )
                        .into_any_element(),
                );
            }
            if text.secret_count > 0 {
                let rendered = loaded.markdown.is_some() && !reader.source;
                let mut row = note().text_color(th.warning).child(tn(
                    "desktop.reader.secrets",
                    text.secret_count,
                    &[],
                ));
                if rendered {
                    let label = t(if reader.reveal_all {
                        "desktop.reader.hide"
                    } else {
                        "desktop.show"
                    });
                    row = row.child(link("reader-reveal-all", label).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            if let Some(reader) = this.reader.as_mut() {
                                reader.reveal_all = !reader.reveal_all;
                            }
                            cx.notify();
                        },
                    )));
                } else {
                    row = row.child(
                        div()
                            .text_color(th.fg(0.6))
                            .child(t("desktop.reader.secretsClick")),
                    );
                }
                out.push(row.into_any_element());
            }
        }
        out
    }

    /// The file itself, or loading / error.
    fn file_view(&self, reader: &Reader, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        match &reader.state {
            State::Opening | State::Loading => div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(r(10.))
                .text_color(th.fg(0.6))
                .child(widgets::spinner_icon("reader-spinner", 16., th.accent))
                .child(tf("desktop.reader.loading", &[file_name(&reader.path)]))
                .into_any_element(),
            State::Failed(error) => self.reader_error(error, cx),
            State::Ready(loaded) => match &loaded.file.content {
                FileContent::Markdown { .. } if !reader.source => {
                    self.markdown_view(reader, loaded, cx)
                }
                FileContent::Markdown { .. }
                | FileContent::Code { .. }
                | FileContent::Text { .. } => self.code_view(reader, loaded, cx),
                FileContent::Image {
                    format,
                    width,
                    height,
                    file,
                } => {
                    let mut caption = format.to_uppercase();
                    if let (Some(w), Some(h)) = (width, height) {
                        caption = format!("{caption} · {w} × {h}");
                    }
                    caption = format!("{caption} · {}", logic::human_size(loaded.file.size));
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .gap(r(8.))
                        .child(
                            div().flex_1().min_h_0().p(r(8.)).child(
                                img(PathBuf::from(file))
                                    .size_full()
                                    .object_fit(ObjectFit::ScaleDown),
                            ),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(r(12.))
                                .text_color(th.fg(0.55))
                                .child(caption),
                        )
                        .into_any_element()
                }
                FileContent::Binary { mime } => {
                    self.binary_card(mime, loaded.file.size, t("desktop.reader.binary"), cx)
                }
                FileContent::TooLarge { mime, .. } => self.binary_card(
                    mime,
                    loaded.file.size,
                    tf(
                        "desktop.reader.tooLarge",
                        &[&logic::human_size(MAX_FILE_BYTES)],
                    ),
                    cx,
                ),
            },
        }
    }

    fn reader_error(&self, error: &ReaderError, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let (headline, detail) = logic::describe(error);
        let invalid = matches!(error, ReaderError::InvalidSkill { .. });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(r(10.))
            .pt(r(16.))
            .child(
                div()
                    .text_size(r(14.))
                    .font_weight(th.strong)
                    .text_color(if invalid { th.warning } else { th.urgent })
                    .child(headline),
            )
            .children(detail.map(|d| div().text_size(r(12.5)).text_color(th.fg(0.65)).child(d)))
            .child(
                div()
                    .flex()
                    .gap(r(8.))
                    .pt(r(4.))
                    .child(self.button(
                        "reader-retry",
                        t("desktop.reader.retry"),
                        cx.listener(|this, _: &ClickEvent, _, cx| this.reader_retry(cx)),
                    ))
                    .child(self.button(
                        "reader-open-folder",
                        t("menu.openFolder"),
                        cx.listener(|this, _: &ClickEvent, _, cx| {
                            let folder = this.reader_path(false);
                            this.reader_open_with_system(folder, cx)
                        }),
                    )),
            )
            .into_any_element()
    }

    /// A file the reader does not draw: its type and size, Open and Reveal.
    fn binary_card(
        &self,
        mime: &str,
        size: u64,
        why: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let name = self
            .reader
            .as_ref()
            .map(|r| file_name(&r.path).to_owned())
            .unwrap_or_default();
        div()
            .pt(r(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(r(8.))
                    .p(r(16.))
                    .rounded(th.round(3.))
                    .border_1()
                    .border_color(th.fg(0.14))
                    .child(
                        div()
                            .font_family(th.mono)
                            .font_weight(th.strong)
                            .child(name),
                    )
                    .child(
                        div()
                            .text_size(r(12.5))
                            .text_color(th.fg(0.6))
                            .child(format!("{mime} · {}", logic::human_size(size))),
                    )
                    .child(div().text_size(r(12.5)).child(why))
                    .child(
                        div()
                            .flex()
                            .gap(r(8.))
                            .pt(r(4.))
                            .child(self.button(
                                "reader-open-file",
                                t("desktop.reader.open"),
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    let file = this.reader_path(true);
                                    this.reader_open_with_system(file, cx)
                                }),
                            ))
                            .child(self.button(
                                "reader-reveal",
                                t("desktop.reader.reveal"),
                                cx.listener(|this, _: &ClickEvent, _, cx| this.reader_reveal(cx)),
                            )),
                    ),
            )
            .into_any_element()
    }

    // ------------------------------------------------------------- tree

    /// The file tree: a virtualized list (up to 2,000 entries).
    fn tree_list(&self, reader: &Reader, cx: &mut Context<Self>) -> AnyElement {
        let Some(opened) = reader.opened.clone() else {
            return div().into_any_element();
        };
        let count = opened.tree.entries.len() + usize::from(opened.tree.truncated);
        uniform_list(
            "reader-tree",
            count,
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .map(|i| this.tree_row(&opened, i, cx))
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(reader.tree_scroll.clone())
        .flex_1()
        .size_full()
        .into_any_element()
    }

    fn tree_row(&self, opened: &Opened, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let row = div()
            .id(("tree", index))
            .h(r(TREE_ROW))
            .w_full()
            .flex()
            .items_center()
            .gap(r(6.))
            .px(r(6.))
            .rounded(th.round(2.))
            .text_size(r(12.5))
            .whitespace_nowrap()
            .overflow_hidden();
        let Some(entry) = opened.tree.entries.get(index) else {
            return row
                .text_color(th.fg(0.5))
                .child(tf(
                    "desktop.reader.treeTruncated",
                    &[&opened.tree.max_entries.to_string()],
                ))
                .into_any_element();
        };
        let current = self.reader.as_ref().is_some_and(|r| r.path == entry.path);
        let row = row.pl(r(6. + 12. * entry.depth as f32));
        let path = entry.path.clone();
        let open = move |row: gpui::Stateful<gpui::Div>, cx: &mut Context<Self>| {
            row.cursor_pointer().hover(|s| s.bg(th.fg(0.06))).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.reader_go(path.clone(), cx)),
            )
        };
        let name = div()
            .min_w_0()
            .overflow_hidden()
            .text_ellipsis()
            .child(entry.name.clone());
        match &entry.kind {
            EntryKind::File { .. } => open(row, cx)
                .when(current, |d| d.bg(th.selection))
                .child(name)
                .into_any_element(),
            EntryKind::Folder { error, .. } => row
                .text_color(th.fg(0.6))
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .font_weight(th.strong)
                        .child(format!("{}/", entry.name)),
                )
                .children(
                    error
                        .clone()
                        .map(|e| div().text_color(th.warning).text_size(r(11.5)).child(e)),
                )
                .into_any_element(),
            EntryKind::Link { target, inside } => {
                let row = if *inside {
                    open(row, cx).when(current, |d| d.bg(th.selection))
                } else {
                    row.opacity(0.55)
                };
                row.child(name)
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_color(th.fg(0.5))
                            .child(format!("→ {target}")),
                    )
                    .into_any_element()
            }
            EntryKind::Collapsed { count, .. } => row
                .text_color(th.fg(0.5))
                .child(name)
                .child(tn("desktop.reader.items", *count, &[]))
                .into_any_element(),
        }
    }

    // ------------------------------------------------------------- code

    /// Text with line numbers, virtualized; scrolls sideways for long
    /// lines.
    fn code_view(
        &self,
        reader: &Reader,
        loaded: &Arc<Loaded>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let Some(body) = loaded.text() else {
            return div().into_any_element();
        };
        let widest = logic::widest_line(body);
        let digits = body.lines.len().max(1).to_string().len();
        let loaded = loaded.clone();
        div()
            .flex_1()
            .min_h_0()
            .size_full()
            .rounded(th.round(2.))
            .bg(th.fg(0.03))
            .py(r(6.))
            .child(
                uniform_list(
                    "reader-code",
                    body.lines.len(),
                    cx.processor(move |this, range: Range<usize>, _, cx| {
                        range
                            .map(|i| this.code_line(&loaded, i, digits, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .track_scroll(reader.code_scroll.clone())
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .with_width_from_item(Some(widest))
                .size_full(),
            )
            .into_any_element()
    }

    fn code_line(
        &self,
        loaded: &Loaded,
        index: usize,
        digits: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let Some(body) = loaded.text() else {
            return div().into_any_element();
        };
        let revealed = self.reader.as_ref().map(|r| &r.revealed);
        let line = logic::draw_line(body, index, |span| {
            revealed.is_some_and(|set| set.contains(&(index, span)))
        });
        let highlights: Vec<(Range<usize>, HighlightStyle)> = line
            .pieces
            .iter()
            .filter_map(|piece| {
                let style = if piece.masked {
                    HighlightStyle {
                        color: Some(th.warning),
                        background_color: Some(Hsla {
                            a: 0.12,
                            ..th.warning
                        }),
                        ..Default::default()
                    }
                } else {
                    class_style(&th, piece.class?)
                };
                Some((piece.range.clone(), style))
            })
            .collect();
        let masked: Vec<(Range<usize>, usize)> = line
            .pieces
            .iter()
            .filter(|p| p.masked)
            .filter_map(|p| Some((p.range.clone(), p.secret?)))
            .collect();
        let styled = StyledText::new(line.text).with_highlights(highlights);
        let text: AnyElement = if masked.is_empty() {
            styled.into_any_element()
        } else {
            let this = cx.entity().downgrade();
            let spans: Vec<usize> = masked.iter().map(|(_, s)| *s).collect();
            InteractiveText::new(("code-secret", index), styled)
                .on_click(
                    masked.into_iter().map(|(r, _)| r).collect(),
                    move |ix, _, cx| {
                        let span = spans[ix];
                        let _ = this.update(cx, |this, cx| {
                            if let Some(reader) = this.reader.as_mut() {
                                reader.revealed.insert((index, span));
                            }
                            cx.notify();
                        });
                    },
                )
                .into_any_element()
        };
        div()
            .h(r(CODE_LINE))
            .flex()
            .items_center()
            .font_family(th.mono)
            .text_size(r(12.5))
            .whitespace_nowrap()
            .child(
                div()
                    .flex_none()
                    .w(r(9. * digits as f32 + 16.))
                    .pr(r(12.))
                    .flex()
                    .justify_end()
                    .text_color(th.fg(0.4))
                    .child((index + 1).to_string()),
            )
            .child(div().pr(r(16.)).child(text))
            .into_any_element()
    }

    // --------------------------------------------------------- Markdown

    /// Rendered Markdown: the frontmatter as a key/value card, then the
    /// blocks. Relative links open in the reader, web links in the browser.
    fn markdown_view(
        &self,
        reader: &Reader,
        loaded: &Arc<Loaded>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let Some((masked, clear)) = &loaded.markdown else {
            return div().into_any_element();
        };
        let md = if reader.reveal_all { clear } else { masked };
        let mut doc = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(r(10.))
            .pr(r(12.))
            .pb(r(24.));
        if let FileContent::Markdown {
            frontmatter: Some(front),
            ..
        } = &loaded.file.content
        {
            let mut card = div()
                .flex()
                .flex_col()
                .gap(r(4.))
                .p(r(12.))
                .rounded(th.round(3.))
                .border_1()
                .border_color(th.fg(0.14))
                .bg(th.fg(0.03))
                .text_size(r(12.5));
            for (key, value) in &front.fields {
                card = card.child(
                    div()
                        .flex()
                        .gap(r(12.))
                        .child(
                            div()
                                .min_w(r(72.))
                                .flex_none()
                                .font_family(th.mono)
                                .text_color(th.syntax.key)
                                .child(key.clone()),
                        )
                        .child(div().flex_1().min_w_0().child(value.clone())),
                );
            }
            if let Some(problem) = &front.problem {
                card = card.child(div().text_color(th.warning).child(problem.clone()));
            }
            doc = doc.child(card);
        }
        for (index, block) in md.blocks.iter().enumerate() {
            doc = doc.child(self.md_block(index, block, cx));
        }
        div()
            .id("reader-doc")
            .flex_1()
            .min_h_0()
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&reader.doc_scroll)
            .child(doc)
            .into_any_element()
    }

    fn md_block(&self, index: usize, block: &logic::Block, cx: &mut Context<Self>) -> AnyElement {
        let th = self.theme;
        let element: AnyElement = match &block.kind {
            BlockKind::Heading(level, inline) => {
                let size = match level {
                    1 => 20.,
                    2 => 17.,
                    3 => 15.,
                    _ => 14.,
                };
                div()
                    .pt(r(if *level <= 2 { 8. } else { 4. }))
                    .text_size(r(size))
                    .font_weight(th.strong)
                    .line_height(r(size * 1.35))
                    .child(self.inline(("md", index), inline, cx))
                    .into_any_element()
            }
            BlockKind::Paragraph(inline) => div()
                .text_size(r(13.5))
                .line_height(r(21.))
                .child(self.inline(("md", index), inline, cx))
                .into_any_element(),
            BlockKind::Item(marker, inline) => div()
                .flex()
                .gap(r(8.))
                .text_size(r(13.5))
                .line_height(r(21.))
                .child(
                    div()
                        .flex_none()
                        .min_w(r(16.))
                        .text_color(th.fg(0.55))
                        .child(marker.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.inline(("md", index), inline, cx)),
                )
                .into_any_element(),
            BlockKind::Code { text, .. } => div()
                .id(("md-code", index))
                .flex()
                .flex_col()
                .p(r(10.))
                .rounded(th.round(3.))
                .bg(th.fg(0.06))
                .font_family(th.mono)
                .text_size(r(12.5))
                .line_height(r(19.))
                .overflow_x_scroll()
                .children(text.split('\n').map(|line| {
                    div()
                        .whitespace_nowrap()
                        .child(line.replace('\t', "    "))
                        .into_any_element()
                }))
                .into_any_element(),
            BlockKind::Rule => div().h(px(1.)).my(r(4.)).bg(th.fg(0.14)).into_any_element(),
            BlockKind::Table(rows) => {
                let mut table = div()
                    .flex()
                    .flex_col()
                    .rounded(th.round(2.))
                    .border_1()
                    .border_color(th.fg(0.14))
                    .text_size(r(12.5));
                for (row_index, row) in rows.iter().enumerate() {
                    let mut line = div()
                        .flex()
                        .when(row_index > 0, |d| d.border_t_1().border_color(th.fg(0.1)))
                        .when(row_index == 0, |d| d.font_weight(th.strong).bg(th.fg(0.04)));
                    for (cell_index, cell) in row.iter().enumerate() {
                        line = line.child(div().flex_1().min_w_0().px(r(8.)).py(r(5.)).child(
                            self.inline(
                                SharedString::from(format!("md-{index}-{row_index}-{cell_index}")),
                                cell,
                                cx,
                            ),
                        ));
                    }
                    table = table.child(line);
                }
                table.into_any_element()
            }
        };
        div()
            .ml(r(18. * block.indent as f32))
            .when(block.quote, |d| {
                d.border_l_2()
                    .border_color(th.fg(0.2))
                    .pl(r(12.))
                    .text_color(th.fg(0.75))
            })
            .child(element)
            .into_any_element()
    }

    /// Styled text with clickable links.
    fn inline(
        &self,
        id: impl Into<gpui::ElementId>,
        inline: &Inline,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let th = self.theme;
        let highlights: Vec<(Range<usize>, HighlightStyle)> = inline
            .runs
            .iter()
            .map(|(range, flags)| (range.clone(), inline_style(&th, *flags)))
            .collect();
        let styled = StyledText::new(inline.text.clone()).with_highlights(highlights);
        if inline.links.is_empty() {
            return styled.into_any_element();
        }
        let this = cx.entity().downgrade();
        let hrefs: Vec<String> = inline.links.iter().map(|(_, h)| h.clone()).collect();
        InteractiveText::new(id, styled)
            .on_click(
                inline.links.iter().map(|(r, _)| r.clone()).collect(),
                move |ix, _, cx| {
                    let href = hrefs[ix].clone();
                    let _ = this.update(cx, |this, cx| this.reader_link(&href, cx));
                },
            )
            .into_any_element()
    }
}

/// The last part of a path.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// A token class in the theme's colours.
pub fn class_style(th: &Theme, class: TokenClass) -> HighlightStyle {
    let s = th.syntax;
    let color = |c: Hsla| HighlightStyle {
        color: Some(c),
        ..Default::default()
    };
    match class {
        TokenClass::Keyword => color(s.keyword),
        TokenClass::String => color(s.string),
        TokenClass::Comment => HighlightStyle {
            color: Some(s.comment),
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        },
        TokenClass::Number | TokenClass::Constant => color(s.number),
        TokenClass::Function => color(s.function),
        TokenClass::Type => color(s.kind),
        TokenClass::Key => color(s.key),
        TokenClass::Operator | TokenClass::Punctuation => color(th.fg(0.6)),
        TokenClass::Heading => HighlightStyle {
            color: Some(s.heading),
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        },
        TokenClass::Link => HighlightStyle {
            color: Some(s.link),
            underline: Some(UnderlineStyle {
                thickness: px(1.),
                ..Default::default()
            }),
            ..Default::default()
        },
        TokenClass::Emphasis => HighlightStyle {
            font_style: Some(FontStyle::Italic),
            ..Default::default()
        },
        TokenClass::Strong => HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            ..Default::default()
        },
        TokenClass::Code => color(s.string),
    }
}

/// Rendered Markdown's inline styles.
fn inline_style(th: &Theme, flags: u8) -> HighlightStyle {
    let mut style = HighlightStyle::default();
    if flags & logic::STRONG != 0 {
        style.font_weight = Some(FontWeight::BOLD);
    }
    if flags & logic::EMPHASIS != 0 {
        style.font_style = Some(FontStyle::Italic);
    }
    if flags & logic::CODE != 0 {
        style.color = Some(th.syntax.string);
        style.background_color = Some(th.fg(0.08));
    }
    if flags & logic::STRIKE != 0 {
        style.strikethrough = Some(gpui::StrikethroughStyle {
            thickness: px(1.),
            ..Default::default()
        });
    }
    if flags & logic::LINK != 0 {
        style.color = Some(th.syntax.link);
        style.underline = Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        });
    }
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tree_is_a_rail_or_a_picker() {
        // Until `t` is pressed: a rail when wide, hidden in two columns.
        assert_eq!(tree_mode(Columns::Wide, None), TreeMode::Rail);
        assert_eq!(tree_mode(Columns::Two, None), TreeMode::Hidden);
        assert_eq!(tree_mode(Columns::Two, Some(true)), TreeMode::Rail);
        assert_eq!(tree_mode(Columns::Wide, Some(false)), TreeMode::Hidden);
        // One column: always the header picker, whatever `t` says.
        assert_eq!(tree_mode(Columns::One, Some(true)), TreeMode::Picker);
        assert_eq!(tree_mode(Columns::One, None), TreeMode::Picker);
    }

    #[test]
    fn a_new_reader_starts_on_skill_md() {
        let reader = Reader::new("skill-1".into(), None);
        assert_eq!(reader.path, SKILL_FILE);
        assert!(matches!(reader.state, State::Opening));
        assert!(!reader.source && !reader.picker_open);
    }

    #[test]
    fn a_new_load_forgets_revealed_secrets() {
        let mut reader = Reader::new("skill-1".into(), None);
        reader.revealed.insert((1, 2));
        reader.reveal_all = true;
        reader.picker_open = true;
        let generation = reader.begin("scripts/run.py".into(), State::Loading);
        assert_eq!(generation, 1);
        assert!(reader.revealed.is_empty() && !reader.reveal_all && !reader.picker_open);
        assert_eq!(reader.path, "scripts/run.py");
        assert_eq!(reader.begin("SKILL.md".into(), State::Loading), 2);
    }
}
