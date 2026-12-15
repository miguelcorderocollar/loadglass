use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

fn fixture_home() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/reader/home")
}

/// A private copy of `fixtures/reader` (links kept as links), plus what git
/// cannot hold: a `.git` folder and a file over the 20 MB cap.
struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "loadglass-reader-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        copy_tree(&fixture_home().join(".."), &root);
        let skill = root.join("home/.claude/skills/kitchen-sink");
        fs::create_dir_all(skill.join(".git")).unwrap();
        fs::write(skill.join(".git/config"), "[core]\n").unwrap();
        let huge = fs::File::create(skill.join("data/huge.bin.txt")).unwrap();
        huge.set_len(MAX_FILE_BYTES + 1).unwrap();
        Self { root }
    }

    fn skill(&self) -> SkillFolder {
        SkillFolder::open_with_home(
            &self.root.join("home/.claude/skills/kitchen-sink"),
            Some(&self.root.join("home")),
        )
        .unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(entry.path()).unwrap(), &target).unwrap();
        } else if kind.is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).unwrap();
        }
    }
}

fn read(skill: &SkillFolder, path: &str) -> SkillFile {
    skill
        .read(path, &ReadOptions::default())
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// `(text, class)` pairs for one file, classed spans only.
fn classed(file: &SkillFile) -> Vec<(String, TokenClass)> {
    let body = file.content.text().expect("a text file");
    body.lines
        .iter()
        .flat_map(|line| &line.spans)
        .filter_map(|span| Some((body.span_text(span).to_owned(), span.class?)))
        .collect()
}

fn has(tokens: &[(String, TokenClass)], text: &str, class: TokenClass) -> bool {
    tokens.iter().any(|(t, c)| t == text && *c == class)
}

#[test]
fn opening_needs_skill_md_and_says_the_skill_is_invalid() {
    let sandbox = Sandbox::new();
    let error = SkillFolder::open_with_home(
        &sandbox.root.join("home/.claude/skills/no-skill-md"),
        Some(&sandbox.root.join("home")),
    )
    .unwrap_err();
    assert_eq!(error.code(), "invalid-skill");
    let message = error.to_string();
    assert!(message.contains("invalid skill"), "{message}");
    assert!(message.contains("SKILL.md"), "{message}");
    assert!(
        message.contains("~/.claude/skills/no-skill-md"),
        "{message}"
    );
    // The SKILL.md path itself opens its folder.
    let by_file = SkillFolder::open(
        &sandbox
            .root
            .join("home/.claude/skills/kitchen-sink/SKILL.md"),
    )
    .unwrap();
    assert_eq!(by_file.root(), sandbox.skill().root());
    let missing = SkillFolder::open(&sandbox.root.join("home/nope")).unwrap_err();
    assert_eq!(missing.code(), "not-found");
}

#[test]
fn tree_hides_git_collapses_node_modules_and_lists_links_unfollowed() {
    let sandbox = Sandbox::new();
    let tree = sandbox.skill().list_files().unwrap();
    assert_eq!(tree.root, "~/.claude/skills/kitchen-sink");
    assert!(!tree.truncated);
    assert_eq!(tree.entries[0].path, "SKILL.md", "SKILL.md leads");
    let find = |path: &str| tree.entries.iter().find(|entry| entry.path == path);
    assert!(
        tree.entries
            .iter()
            .all(|entry| !entry.path.contains(".git")),
        ".git is hidden"
    );
    assert_eq!(
        find("node_modules").map(|entry| &entry.kind),
        Some(&EntryKind::Collapsed {
            count: 5,
            count_capped: false
        })
    );
    assert!(
        tree.entries
            .iter()
            .all(|entry| !entry.path.starts_with("node_modules/"))
    );
    match &find("escape").unwrap().kind {
        EntryKind::Link { target, inside } => {
            assert_eq!(target, "../../../../outside");
            assert!(!inside);
        }
        other => panic!("escape should be a link, got {other:?}"),
    }
    assert!(
        tree.entries
            .iter()
            .all(|entry| !entry.path.starts_with("escape/")),
        "a link to a folder is never walked"
    );
    assert!(matches!(
        find("notes-link.txt").unwrap().kind,
        EntryKind::Link { inside: true, .. }
    ));
    assert!(matches!(
        find("scripts/run.py").unwrap().kind,
        EntryKind::File { size } if size > 0
    ));
    // Folders come before files at each level.
    let top: Vec<&str> = tree
        .entries
        .iter()
        .filter(|entry| entry.depth == 0)
        .map(|entry| entry.name.as_str())
        .collect();
    let first_file = top
        .iter()
        .skip(1)
        .position(|name| name.contains('.'))
        .unwrap();
    assert!(
        top[1..=first_file].iter().all(|name| !name.contains('.')),
        "{top:?}"
    );
}

#[test]
fn tree_stops_at_the_depth_and_entry_caps() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let tree = skill.list_files().unwrap();
    let deepest = tree.entries.iter().map(|entry| entry.depth).max().unwrap();
    assert_eq!(deepest, MAX_TREE_DEPTH - 1);
    let limited = tree
        .entries
        .iter()
        .find(|entry| {
            matches!(
                entry.kind,
                EntryKind::Folder {
                    depth_limited: true,
                    ..
                }
            )
        })
        .expect("the deep folder is marked");
    assert_eq!(limited.depth, MAX_TREE_DEPTH - 1);
    assert!(
        tree.entries
            .iter()
            .all(|entry| !entry.path.ends_with("bottom.txt"))
    );

    let many = skill.root().join("many");
    fs::create_dir_all(&many).unwrap();
    for index in 0..MAX_TREE_ENTRIES {
        fs::write(many.join(format!("f{index:04}.txt")), "x").unwrap();
    }
    let tree = skill.list_files().unwrap();
    assert!(tree.truncated);
    assert_eq!(tree.entries.len(), MAX_TREE_ENTRIES);
}

#[test]
fn reads_stay_inside_the_skill_folder() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let options = ReadOptions::default();
    for path in [
        "../no-skill-md/README.md",
        "../../../../outside/private.txt",
        "scripts/../../no-skill-md/README.md",
    ] {
        let error = skill.read(path, &options).unwrap_err();
        assert_eq!(error.code(), "outside-folder", "{path}: {error}");
    }
    let absolute = sandbox.root.join("outside/private.txt");
    let error = skill
        .read(absolute.to_str().unwrap(), &options)
        .unwrap_err();
    assert_eq!(error.code(), "outside-folder");
    let error = skill.read("/etc/passwd", &options).unwrap_err();
    assert_eq!(error.code(), "outside-folder");

    // Links that leave the folder are refused with their target named.
    let error = skill.read("escape-file.txt", &options).unwrap_err();
    assert_eq!(error.code(), "outside-folder");
    assert!(
        error
            .to_string()
            .contains("../../../../outside/private.txt"),
        "{error}"
    );
    let error = skill.read("escape/private.txt", &options).unwrap_err();
    assert_eq!(error.code(), "outside-folder");
    assert_eq!(
        error,
        ReaderError::OutsideFolder {
            path: "escape".into(),
            target: Some("../../../../outside".into())
        },
        "the linked folder on the way is named"
    );
    let json = serde_json::to_value(&error).unwrap();
    assert_eq!(json["code"], "outside-folder");
    assert!(!json.to_string().contains("This file is outside"));

    // Inside is fine, also through `..` and an absolute path, and a link
    // whose target stays inside.
    assert_eq!(read(&skill, "scripts/../notes.txt").path, "notes.txt");
    let inside = skill.root().join("notes.txt");
    assert_eq!(
        read(&skill, inside.to_str().unwrap()).content.kind(),
        "text"
    );
    assert_eq!(read(&skill, "notes-link.txt").content.kind(), "text");

    assert_eq!(
        skill.read(".git/config", &options).unwrap_err().code(),
        "hidden"
    );
    assert_eq!(
        skill.read("scripts", &options).unwrap_err().code(),
        "is-folder"
    );
    let missing = skill.read("nope.md", &options).unwrap_err();
    assert_eq!(missing.code(), "not-found");
    assert!(missing.to_string().contains("nope.md"));
}

#[test]
fn unreadable_files_report_permission_denied_with_a_short_path() {
    use std::os::unix::fs::PermissionsExt;
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let path = skill.root().join("locked.txt");
    fs::write(&path, "secret").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // Running as root: permissions do not apply.
        return;
    }
    let error = skill
        .read("locked.txt", &ReadOptions::default())
        .unwrap_err();
    assert_eq!(error.code(), "permission-denied");
    assert!(error.to_string().contains("locked.txt"));
    assert!(!error.to_string().contains(sandbox.root.to_str().unwrap()));
}

#[test]
fn every_kind_is_typed() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let kinds = [
        ("SKILL.md", "markdown"),
        ("reference/guide.md", "markdown"),
        ("scripts/run.py", "code"),
        ("scripts/setup.sh", "code"),
        ("config/settings.json", "code"),
        ("config/workflow.yaml", "code"),
        ("config/app.toml", "code"),
        ("src/index.ts", "code"),
        ("notes.txt", "text"),
        ("assets/logo.png", "image"),
        ("assets/icon.svg", "image"),
        ("assets/font.ttf", "binary"),
        ("data/latin1.txt", "binary"),
        ("data/big.txt", "text"),
        ("data/huge.bin.txt", "too_large"),
    ];
    for (path, kind) in kinds {
        assert_eq!(read(&skill, path).content.kind(), kind, "{path}");
    }
    match read(&skill, "SKILL.md").content {
        FileContent::Markdown {
            frontmatter: Some(block),
            text,
        } => {
            assert_eq!(block.fields["name"], "kitchen-sink");
            assert_eq!(block.body_line, 5);
            assert!(text.text[block.body_start..].starts_with("\n# Kitchen sink"));
        }
        other => panic!("SKILL.md: {other:?}"),
    }
    assert!(matches!(
        read(&skill, "reference/guide.md").content,
        FileContent::Markdown {
            frontmatter: None,
            ..
        }
    ));
    match read(&skill, "scripts/run.py").content {
        FileContent::Code { language, .. } => assert_eq!(language, "Python"),
        other => panic!("{other:?}"),
    }
    match read(&skill, "assets/logo.png").content {
        FileContent::Image {
            format,
            width,
            height,
            file,
        } => {
            assert_eq!((format.as_str(), width, height), ("png", Some(3), Some(2)));
            assert!(Path::new(&file).starts_with(skill.root()));
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        read(&skill, "assets/icon.svg").content,
        FileContent::Image {
            width: Some(24),
            height: Some(16),
            ..
        }
    ));
    assert_eq!(
        read(&skill, "assets/font.ttf").content,
        FileContent::Binary {
            mime: "font/ttf".into()
        }
    );
}

#[test]
fn text_is_capped_and_large_files_are_never_opened() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let big = read(&skill, "data/big.txt");
    let body = big.content.text().unwrap();
    assert!(body.truncated);
    assert!(big.size > MAX_TEXT_BYTES);
    assert!(body.text.len() as u64 <= MAX_TEXT_BYTES);
    assert!(body.text.ends_with('\n'), "cut at a line break");
    let huge = read(&skill, "data/huge.bin.txt");
    assert_eq!(huge.size, MAX_FILE_BYTES + 1);
    assert_eq!(
        huge.content,
        FileContent::TooLarge {
            mime: "application/octet-stream".into(),
            limit: MAX_FILE_BYTES
        }
    );
    let small = read(&skill, "notes.txt");
    assert!(!small.content.text().unwrap().truncated);
}

#[test]
fn a_truncated_read_never_splits_a_character() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    // 'é' is two bytes; an odd prefix puts the cut inside one.
    let text = format!("x{}", "é".repeat(MAX_TEXT_BYTES as usize));
    fs::write(skill.root().join("wide.txt"), text).unwrap();
    let file = read(&skill, "wide.txt");
    let body = file.content.text().expect("still text, not binary");
    assert!(body.truncated);
    assert!(body.text.len() as u64 <= MAX_TEXT_BYTES);
}

#[test]
fn secrets_are_masked_unless_revealed() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let masked = read(&skill, "config/settings.json");
    let body = masked.content.text().unwrap();
    assert_eq!(body.secret_count, 2);
    assert!(!body.secrets_revealed);
    assert!(!body.text.contains("abc123def456ghi789jkl"));
    assert!(!body.text.contains("s3cretpass"));
    assert!(body.text.contains("\"apiKey\": \"*********************\""));
    assert!(body.text.contains("postgres://reader:**********@db"));
    let json = serde_json::to_string(&masked).unwrap();
    assert!(!json.contains("abc123def456ghi789jkl") && !json.contains("s3cretpass"));
    assert!(json.contains(r#""secret":true"#));

    let revealed = skill
        .read(
            "config/settings.json",
            &ReadOptions {
                reveal_secrets: true,
                ..ReadOptions::default()
            },
        )
        .unwrap();
    let body = revealed.content.text().unwrap();
    assert!(body.secrets_revealed);
    assert!(body.text.contains("abc123def456ghi789jkl"));
    let secret_spans: Vec<&str> = body
        .lines
        .iter()
        .flat_map(|line| &line.spans)
        .filter(|span| span.secret)
        .map(|span| body.span_text(span))
        .collect();
    assert_eq!(secret_spans, ["abc123def456ghi789jkl", "s3cretpass"]);

    // Secrets in Markdown, Python, and shell, and token shapes in any text.
    for (path, plain) in [
        ("SKILL.md", "abc123def456ghi789"),
        ("scripts/run.py", "hunter2-fixture-value"),
        ("scripts/setup.sh", "ab12cd34ef56gh78ij90"),
    ] {
        let body = read(&skill, path).content.text().unwrap().clone();
        assert_eq!(body.secret_count, 1, "{path}");
        assert!(!body.text.contains(plain), "{path}");
    }
    let token = format!("gh{}_{}", "p", "A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6Q7r8");
    fs::write(
        skill.root().join("token.txt"),
        format!("Use {token}.\nos.environ[\"TOKEN\"] and token = getpass()\n"),
    )
    .unwrap();
    let body = read(&skill, "token.txt").content.text().unwrap().clone();
    assert_eq!(body.secret_count, 1);
    assert!(body.text.starts_with("Use ****"));
    assert!(
        body.text.contains("getpass()"),
        "expressions are not secrets"
    );
}

#[test]
fn lines_cover_the_text_exactly() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    for path in [
        "SKILL.md",
        "scripts/run.py",
        "config/settings.json",
        "notes.txt",
    ] {
        let file = read(&skill, path);
        let body = file.content.text().unwrap();
        let rebuilt: Vec<String> = body
            .lines
            .iter()
            .map(|line| {
                let mut end = line.range.start;
                for span in &line.spans {
                    assert_eq!(span.range.start, end, "{path}: spans are contiguous");
                    end = span.range.end;
                }
                assert_eq!(end, line.range.end, "{path}");
                line.spans.iter().map(|span| body.span_text(span)).collect()
            })
            .collect();
        assert_eq!(rebuilt.join("\n") + "\n", body.text, "{path}");
    }
}

#[test]
fn json_lines_are_segments_without_offsets() {
    let sandbox = Sandbox::new();
    let file = read(&sandbox.skill(), "config/app.toml");
    let json = serde_json::to_value(&file).unwrap();
    assert_eq!(json["kind"], "code");
    assert_eq!(json["language"], "TOML");
    assert_eq!(json["path"], "config/app.toml");
    assert_eq!(json["highlighted"], true);
    assert_eq!(json["truncated"], false);
    assert_eq!(
        json["lines"][2],
        serde_json::json!([
            {"text": "host", "class": "key"},
            {"text": " "},
            {"text": "=", "class": "punctuation"},
            {"text": " "},
            {"text": "\"127.0.0.1\"", "class": "string"}
        ])
    );
}

#[test]
fn token_classes_for_the_main_languages() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    use TokenClass as T;
    let python = classed(&read(&skill, "scripts/run.py"));
    assert!(has(&python, "import", T::Keyword));
    assert!(has(&python, "def", T::Keyword));
    assert!(has(&python, "greet", T::Function));
    assert!(has(&python, "str", T::Type));
    assert!(has(&python, "3", T::Number));
    assert!(has(&python, "# Say hello.", T::Comment));
    assert!(has(&python, "\"__main__\"", T::String));
    assert!(has(&python, "==", T::Operator));

    let shell = classed(&read(&skill, "scripts/setup.sh"));
    assert!(has(&shell, "for", T::Keyword));
    assert!(has(&shell, "# Install the helper.", T::Comment));
    assert!(has(&shell, "\"setting up $f\"", T::String));

    let json = classed(&read(&skill, "config/settings.json"));
    assert!(has(&json, "\"retries\"", T::Key));
    assert!(has(&json, "\"kitchen-sink\"", T::String));
    assert!(has(&json, "3", T::Number));
    assert!(has(&json, "true", T::Constant));
    assert!(has(&json, "{", T::Punctuation));

    let yaml = classed(&read(&skill, "config/workflow.yaml"));
    assert!(has(&yaml, "runs-on", T::Key));
    assert!(has(&yaml, "ubuntu-latest", T::String));
    assert!(has(&yaml, "10", T::Number));
    assert!(has(&yaml, "# CI workflow", T::Comment));

    let toml = classed(&read(&skill, "config/app.toml"));
    assert!(has(&toml, "port", T::Key));
    assert!(has(&toml, "8080", T::Number));
    assert!(has(&toml, "false", T::Constant));

    let typescript = classed(&read(&skill, "src/index.ts"));
    assert!(has(&typescript, "interface", T::Keyword));
    assert!(has(&typescript, "Options", T::Type));
    assert!(has(&typescript, "run", T::Function));
    assert!(has(&typescript, "42", T::Number));
    assert!(has(&typescript, "// Entry point.", T::Comment));

    let markdown = classed(&read(&skill, "SKILL.md"));
    assert!(has(&markdown, "# Kitchen sink", T::Heading));
    assert!(has(&markdown, "this skill", T::Strong));
    assert!(has(&markdown, "reader", T::Emphasis));
    assert!(has(&markdown, "[the guide](reference/guide.md)", T::Link));
    assert!(has(&markdown, "scripts/run.py", T::Code));
    assert!(has(&markdown, "name", T::Key), "frontmatter is YAML");
    assert!(has(&markdown, "---", T::Punctuation));
    assert!(!has(&markdown, "---", T::Heading), "not a setext heading");

    for (_, class) in python.iter().chain(&markdown) {
        assert!(T::ALL.contains(class));
    }
}

#[test]
fn highlighting_can_be_turned_off() {
    let sandbox = Sandbox::new();
    let file = sandbox
        .skill()
        .read(
            "scripts/run.py",
            &ReadOptions {
                highlight: false,
                ..ReadOptions::default()
            },
        )
        .unwrap();
    let body = file.content.text().unwrap();
    assert!(!body.highlighted);
    assert!(
        body.lines
            .iter()
            .flat_map(|line| &line.spans)
            .all(|span| span.class.is_none())
    );
    assert_eq!(file.content.kind(), "code", "still typed as code");
}

#[test]
fn only_the_first_128_kb_are_highlighted() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let line = "x = 1  # a comment\n";
    let text = line.repeat(MAX_HIGHLIGHT_BYTES / line.len() + 100);
    fs::write(skill.root().join("long.py"), &text).unwrap();
    let file = read(&skill, "long.py");
    let body = file.content.text().unwrap();
    assert!(body.highlighted);
    let classed_line = |index: usize| {
        body.lines[index]
            .spans
            .iter()
            .any(|span| span.class.is_some())
    };
    assert!(classed_line(0));
    assert!(
        !classed_line(body.lines.len() - 1),
        "past the budget is plain"
    );
}

#[test]
fn a_skill_md_that_links_outside_never_widens_the_folder() {
    let sandbox = Sandbox::new();
    let installed = sandbox.root.join("home/.claude/skills/linked-skill-md");
    // Opened by its folder or by its SKILL.md path, the root is the folder
    // the skill is installed in, not the folder the link points into.
    for path in [installed.clone(), installed.join("SKILL.md")] {
        let skill = SkillFolder::open_with_home(&path, Some(&sandbox.root.join("home"))).unwrap();
        assert_eq!(skill.root(), fs::canonicalize(&installed).unwrap());
        let tree = skill.list_files().unwrap();
        let paths: Vec<&str> = tree
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect();
        assert_eq!(paths, ["SKILL.md", "scripts", "scripts/own.sh"]);
        assert_eq!(
            tree.entries[0].kind,
            EntryKind::Link {
                target: "../../../../outside/SKILL.md".into(),
                inside: false
            },
            "SKILL.md is listed as a link that leaves"
        );
        let options = ReadOptions::default();
        let error = skill.read_skill_file(&options).unwrap_err();
        assert_eq!(error.code(), "outside-folder");
        assert_eq!(error.target(), Some("../../../../outside/SKILL.md"));
        for sibling in [
            "private.txt",
            "dir/x.txt",
            "../../../../outside/private.txt",
        ] {
            let error = skill.read(sibling, &options).unwrap_err();
            assert!(
                matches!(error.code(), "not-found" | "outside-folder"),
                "{sibling}: {error}"
            );
        }
        assert_eq!(read(&skill, "scripts/own.sh").content.kind(), "code");
    }
    // A SKILL.md that leads nowhere is not a skill.
    let dangling = sandbox.root.join("home/.claude/skills/dangling");
    fs::create_dir_all(&dangling).unwrap();
    std::os::unix::fs::symlink("missing/SKILL.md", dangling.join("SKILL.md")).unwrap();
    assert_eq!(
        SkillFolder::open(&dangling).unwrap_err().code(),
        "invalid-skill"
    );
}

#[test]
fn non_ascii_text_reads_without_panicking() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    let file = read(&skill, "reference/i18n.md");
    let body = file.content.text().unwrap();
    assert!(
        body.text
            .starts_with("Größe: 10\nConfiguración: usa el valor\n")
    );
}

#[test]
fn a_file_swapped_for_a_link_after_the_check_is_not_followed() {
    let sandbox = Sandbox::new();
    let skill = sandbox.skill();
    // `open_no_follow` is what `read` uses after `resolve`: a final link is
    // refused at open time, whatever the path check saw before.
    let link = skill.root().join("swapped.txt");
    std::os::unix::fs::symlink(sandbox.root.join("outside/private.txt"), &link).unwrap();
    assert!(open_no_follow(&link).is_err());
    // A pipe opens without blocking and is then refused by its metadata.
    let fifo = skill.root().join("fifo");
    if std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .is_ok_and(|status| status.success())
    {
        let file = open_no_follow(&fifo).expect("O_NONBLOCK does not wait for a writer");
        assert!(!file.metadata().unwrap().is_file());
    }
    #[cfg(target_os = "linux")]
    {
        let file = open_no_follow(&skill.root().join("notes.txt")).unwrap();
        assert_eq!(opened_path(&file).unwrap(), skill.root().join("notes.txt"));
    }
}

#[test]
fn messages_shorten_the_real_home_too() {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    if home.as_os_str().is_empty() {
        return;
    }
    let shown = tilde(&home.join("x/y"), Some(Path::new("/nonexistent-fake-home")));
    assert_eq!(shown, "~/x/y");
    assert_eq!(
        tilde(Path::new("/fake/h/a"), Some(Path::new("/fake/h"))),
        "~/a"
    );
}
