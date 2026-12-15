//! The skill reader (`Space` on a skill): the skill's files through the
//! core's bounded, read-only [`inventory_core::reader`]. The folder is
//! opened and listed in-process; each file is read on a worker thread, so a
//! large file or the highlighter's first load never freezes the screen
//! (the pane shows a spinner meanwhile).

use crate::model::Row;
use inventory_core::reader::{
    EntryKind, ReadOptions, ReaderError, SKILL_FILE, SkillFile, SkillFolder, TreeEntry,
};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

/// One file read, or why it could not be read.
pub type FileResult = Result<SkillFile, ReaderError>;

pub struct Reader {
    /// The skill's name, for the pane title.
    pub name: String,
    /// The opened folder; `None` when it could not be opened.
    pub folder: Option<SkillFolder>,
    /// Why the folder could not be opened, such as `invalid-skill`.
    pub error: Option<ReaderError>,
    /// The folder listing, `SKILL.md` first.
    pub entries: Vec<TreeEntry>,
    /// The walk stopped at the core's entry cap.
    pub truncated: bool,
    /// Indexes into `entries` of what can be read (files, and links that
    /// stay inside the folder), in list order: `[` and `]` step through it.
    pub files: Vec<usize>,
    /// Index into `files` of the file shown.
    pub current: usize,
    /// The file shown, once read.
    pub file: Option<FileResult>,
    /// A read in progress.
    loading: Option<Receiver<FileResult>>,
    /// Lines scrolled in the content.
    pub scroll: u16,
    /// The largest useful scroll of the last frame (set while drawing).
    pub max_scroll: Cell<u16>,
    /// The file picker of narrow terminals, with its cursor.
    pub picker: Option<usize>,
}

impl Reader {
    /// Opens the reader on `row`'s installed folder and starts reading
    /// `SKILL.md`. A folder without one is shown as an invalid skill.
    pub fn open(row: &Row, home: Option<&Path>) -> Self {
        match skill_folder(row) {
            Some(folder) => Self::open_at(&row.name, &folder, home),
            None => Self::failed(
                &row.name,
                ReaderError::NotFound {
                    path: row.name.clone(),
                },
            ),
        }
    }

    /// Opens the reader on a folder.
    pub fn open_at(name: &str, folder: &Path, home: Option<&Path>) -> Self {
        let folder = match SkillFolder::open_with_home(folder, home) {
            Ok(folder) => folder,
            Err(error) => return Self::failed(name, error),
        };
        let (entries, truncated, error) = match folder.list_files() {
            Ok(tree) => (tree.entries, tree.truncated, None),
            Err(error) => (Vec::new(), false, Some(error)),
        };
        let files = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| readable(entry))
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let current = files
            .iter()
            .position(|&index| entries[index].path == SKILL_FILE)
            .unwrap_or(0);
        let mut reader = Self {
            name: name.to_owned(),
            folder: Some(folder),
            error,
            entries,
            truncated,
            files,
            current,
            file: None,
            loading: None,
            scroll: 0,
            max_scroll: Cell::new(u16::MAX),
            picker: None,
        };
        reader.load();
        reader
    }

    fn failed(name: &str, error: ReaderError) -> Self {
        Self {
            name: name.to_owned(),
            folder: None,
            error: Some(error),
            entries: Vec::new(),
            truncated: false,
            files: Vec::new(),
            current: 0,
            file: None,
            loading: None,
            scroll: 0,
            max_scroll: Cell::new(0),
            picker: None,
        }
    }

    /// The path of the file shown, relative to the folder.
    pub fn current_path(&self) -> Option<&str> {
        self.files
            .get(self.current)
            .and_then(|&index| self.entries.get(index))
            .map(|entry| entry.path.as_str())
    }

    /// Index into `entries` of the file shown.
    pub fn current_entry(&self) -> Option<usize> {
        self.files.get(self.current).copied()
    }

    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Starts reading the current file on a worker thread. Secrets stay
    /// masked: the TUI never asks the core to reveal them.
    fn load(&mut self) {
        self.scroll = 0;
        self.max_scroll.set(u16::MAX);
        self.file = None;
        let (Some(folder), Some(path)) = (self.folder.clone(), self.current_path()) else {
            self.loading = None;
            return;
        };
        let path = path.to_owned();
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let options = ReadOptions {
                reveal_secrets: false,
                highlight: true,
            };
            let _ = sender.send(folder.read(&path, &options));
        });
        self.loading = Some(receiver);
    }

    /// Takes a finished read, if any (called on every tick).
    pub fn poll(&mut self) {
        if let Some(receiver) = &self.loading {
            match receiver.try_recv() {
                Ok(result) => {
                    self.file = Some(result);
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.loading = None,
            }
        }
    }

    /// Waits for the read in progress (tests draw the finished file).
    #[cfg(test)]
    pub fn wait(&mut self) {
        if let Some(receiver) = self.loading.take() {
            self.file = receiver.recv().ok();
        }
    }

    /// `[` / `]`: the previous or next file, wrapping around.
    pub fn step_file(&mut self, delta: isize) {
        if self.files.len() < 2 {
            return;
        }
        let count = self.files.len() as isize;
        self.current = (self.current as isize + delta).rem_euclid(count) as usize;
        self.load();
    }

    /// Shows the file at `index` into `files`.
    pub fn select_file(&mut self, index: usize) {
        if index < self.files.len() && index != self.current {
            self.current = index;
            self.load();
        }
    }

    /// Shows the entry at `index` into `entries`, when it can be read.
    pub fn select_entry(&mut self, index: usize) {
        if let Some(file) = self.files.iter().position(|&entry| entry == index) {
            self.select_file(file);
        }
    }

    pub fn scroll_by(&mut self, delta: i32) {
        let next = (i32::from(self.scroll) + delta).max(0);
        self.scroll = (next as u16).min(self.max_scroll.get());
    }

    pub fn scroll_to_end(&mut self) {
        self.scroll = self.max_scroll.get();
    }

    /// `f`: the file picker, on the file shown.
    pub fn open_picker(&mut self) {
        if !self.files.is_empty() {
            self.picker = Some(self.current);
        }
    }

    pub fn move_picker(&mut self, delta: isize) {
        let last = self.files.len().saturating_sub(1);
        if let Some(cursor) = self.picker.as_mut() {
            *cursor = cursor.saturating_add_signed(delta).min(last);
        }
    }

    pub fn confirm_picker(&mut self) {
        if let Some(cursor) = self.picker.take() {
            self.select_file(cursor);
        }
    }

    /// The file shown (or the folder, for an invalid skill) as an absolute
    /// path, for `e` to open in the default app.
    pub fn open_target(&self) -> Option<PathBuf> {
        let folder = self.folder.as_ref()?;
        Some(match self.current_path() {
            Some(path) => folder.root().join(path),
            None => folder.root().to_path_buf(),
        })
    }

    /// Whether `e` offers to open something.
    pub fn openable(&self) -> bool {
        self.open_target().is_some()
    }
}

fn readable(entry: &TreeEntry) -> bool {
    matches!(
        entry.kind,
        EntryKind::File { .. } | EntryKind::Link { inside: true, .. }
    )
}

/// The folder a skill record is installed in: the parent of each copy's
/// `SKILL.md`, a real folder before a link to one, then by path. The same
/// rule as the CLI's `installed_skill_folder`, so `loadglass read` and the
/// TUI open the same folder.
pub fn skill_folder(row: &Row) -> Option<PathBuf> {
    let paths = row
        .locations
        .iter()
        .map(|location| location.path.as_str())
        .chain(std::iter::once(row.path.as_str()))
        .filter(|path| !path.is_empty());
    paths
        .filter_map(|path| Path::new(path).parent().map(Path::to_path_buf))
        .min_by_key(|folder| (folder.is_symlink(), folder.clone()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    /// A fresh folder under the build's temp dir, removed first if left over.
    pub(crate) fn scratch(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "loadglass-tui-reader-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("scratch dir");
        root
    }

    /// `home/skills/demo`: a SKILL.md, a script, a reference, and an image.
    pub(crate) fn demo_skill(home: &Path) -> PathBuf {
        let folder = home.join("skills/demo");
        fs::create_dir_all(folder.join("scripts")).expect("scripts");
        fs::create_dir_all(folder.join("assets")).expect("assets");
        fs::write(
            folder.join(SKILL_FILE),
            "---\nname: demo\ndescription: Deploys the demo app.\n---\n\n# Demo\n\nRun the **deploy** script, then check `status`.\n\n## Steps\n\n- Build the app\n- Push it with the key below\n  1. nested step\n\n```python\nimport os\nprint(\"ready\")\n```\n\nAPI_KEY=sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789ABCDEF\n",
        )
        .expect("SKILL.md");
        fs::write(
            folder.join("scripts/deploy.py"),
            "#!/usr/bin/env python3\n\"\"\"Deploy the demo.\"\"\"\nimport sys\n\n\ndef main(args):\n    # Push to the server\n    return len(args) + 42\n\n\nif __name__ == \"__main__\":\n    sys.exit(main(sys.argv))\n",
        )
        .expect("deploy.py");
        // A 3x2 PNG header is enough for the size probe.
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        png.extend_from_slice(&[0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 3, 0, 0, 0, 2]);
        png.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        fs::write(folder.join("assets/logo.png"), png).expect("png");
        folder
    }

    #[test]
    fn opens_skill_md_first_and_steps_through_files() {
        let home = scratch("steps");
        let folder = demo_skill(&home);
        let mut reader = Reader::open_at("demo", &folder, Some(&home));
        assert!(reader.error.is_none(), "{:?}", reader.error);
        assert_eq!(reader.current_path(), Some(SKILL_FILE));
        reader.wait();
        assert!(matches!(
            reader
                .file
                .as_ref()
                .map(|f| f.as_ref().map(|f| f.content.kind())),
            Some(Ok("markdown"))
        ));
        let paths = reader
            .files
            .iter()
            .map(|&i| reader.entries[i].path.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            paths,
            ["SKILL.md", "assets/logo.png", "scripts/deploy.py"],
            "{paths:?}"
        );
        reader.step_file(-1);
        assert_eq!(reader.current_path(), Some("scripts/deploy.py"));
        reader.wait();
        assert!(matches!(
            reader
                .file
                .as_ref()
                .map(|f| f.as_ref().map(|f| f.content.kind())),
            Some(Ok("code"))
        ));
        reader.step_file(1);
        assert_eq!(reader.current_path(), Some(SKILL_FILE), "wraps around");
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn a_folder_without_skill_md_is_an_invalid_skill() {
        let home = scratch("invalid");
        let folder = home.join("skills/broken");
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("README.md"), "# not a skill\n").expect("readme");
        let reader = Reader::open_at("broken", &folder, Some(&home));
        let error = reader.error.as_ref().expect("error");
        assert_eq!(error.code(), "invalid-skill");
        assert!(reader.files.is_empty() && !reader.is_loading());
        let _ = fs::remove_dir_all(home);
    }

    #[test]
    fn the_installed_folder_prefers_a_real_folder_over_a_link() {
        let home = scratch("folder");
        let real = demo_skill(&home);
        let link = home.join("linked");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).expect("link");
        let row = Row {
            path: link.join(SKILL_FILE).display().to_string(),
            locations: vec![
                crate::model::Location {
                    path: link.join(SKILL_FILE).display().to_string(),
                    ..Default::default()
                },
                crate::model::Location {
                    path: real.join(SKILL_FILE).display().to_string(),
                    ..Default::default()
                },
            ],
            ..Row::default()
        };
        #[cfg(unix)]
        assert_eq!(skill_folder(&row), Some(real.clone()));
        let _ = fs::remove_dir_all(home);
    }
}
