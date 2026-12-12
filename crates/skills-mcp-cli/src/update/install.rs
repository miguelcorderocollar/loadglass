//! How this copy of Loadglass was installed, and the one command (or link)
//! that updates it. Read-only: it looks at the binary's path and, for
//! system paths, asks pacman who owns it (`pacman -Qo`, which only reads).
//! A package manager that installed Loadglass owns its updates, so the
//! hint names that package manager and never `install.sh`.

use inventory_core::update::{InstallHint, RELEASES_URL, REPOSITORY};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const PLUGIN_ID: &str = "miguelcorderocollar.loadglass";

/// What detection may ask the system. Tests pass fixtures.
pub(crate) trait Probe {
    /// The pacman package that owns `path`, if pacman knows it.
    fn pacman_owner(&self, path: &Path) -> Option<String>;
    /// The package is in a sync repository (not the AUR or a local build).
    fn in_sync_repo(&self, package: &str) -> bool;
    /// `name` is on PATH.
    fn has(&self, name: &str) -> bool;
}

pub(crate) struct System;

impl Probe for System {
    fn pacman_owner(&self, path: &Path) -> Option<String> {
        let output = quiet(Command::new("pacman").arg("-Qqo").arg(path))?;
        let name = output.lines().next()?.trim().to_owned();
        (!name.is_empty() && name.len() <= 100).then_some(name)
    }

    fn in_sync_repo(&self, package: &str) -> bool {
        quiet(Command::new("pacman").arg("-Sqi").arg(package)).is_some()
    }

    fn has(&self, name: &str) -> bool {
        std::env::var_os("PATH")
            .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
    }
}

/// Runs a read-only query; `None` unless it exits 0 within a short time.
fn quiet(command: &mut Command) -> Option<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(status) if status.success() => break,
            Some(_) => return None,
            None if started.elapsed() > std::time::Duration::from_secs(3) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut text).ok()?;
    Some(text)
}

pub(crate) fn install_script_url() -> String {
    format!("https://raw.githubusercontent.com/{REPOSITORY}/main/install.sh")
}

/// Single-quotes `text` for a POSIX shell when it needs it.
fn shell_quote(text: &str) -> String {
    if !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+=:,@~".contains(c))
    {
        text.to_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

fn hint(method: &str, command: Option<String>, url: Option<String>) -> InstallHint {
    InstallHint {
        method: method.into(),
        command,
        url,
        plugin_command: None,
    }
}

/// The checkout a cargo build runs from: the folder above `target/` when
/// the binary sits in `target/[TRIPLE/]release|debug/`.
fn cargo_checkout(exe: &Path) -> Option<PathBuf> {
    let parts: Vec<Component> = exe.components().collect();
    let target = parts.iter().rposition(|c| c.as_os_str() == "target")?;
    let rest: Vec<&str> = parts[target + 1..parts.len().saturating_sub(1)]
        .iter()
        .filter_map(|c| c.as_os_str().to_str())
        .collect();
    let profile = match rest.as_slice() {
        [profile] | [_, profile] => *profile,
        _ => return None,
    };
    if profile != "release" && profile != "debug" {
        return None;
    }
    Some(parts[..target].iter().collect())
}

/// Detects the install method of the binary at `exe` (already resolved).
/// `plugin_dir` is the Omarchy plugin folder, when there is one.
pub(crate) fn detect(
    exe: &Path,
    home: &Path,
    plugin_dir: Option<&Path>,
    probe: &dyn Probe,
) -> InstallHint {
    let text = exe.to_string_lossy();
    let mut found = if text.contains(".app/Contents/") {
        // The macOS app bundles this CLI; the app is what gets updated.
        hint("macosApp", None, Some(RELEASES_URL.into()))
    } else if ["/opt/homebrew/", "/usr/local/Cellar/", "/home/linuxbrew/"]
        .iter()
        .any(|prefix| text.starts_with(prefix))
        || text.contains("/Cellar/loadglass")
    {
        hint("homebrew", Some("brew upgrade loadglass".into()), None)
    } else if let Some(checkout) = cargo_checkout(exe) {
        hint(
            "source",
            Some(format!(
                "cd {} && git pull && cargo build --release --locked",
                shell_quote(&checkout.to_string_lossy())
            )),
            None,
        )
    } else if let Some(package) = (text.starts_with("/usr/") || text.starts_with("/opt/"))
        .then(|| probe.pacman_owner(exe))
        .flatten()
    {
        let command = if probe.in_sync_repo(&package) {
            "sudo pacman -Syu".to_owned()
        } else if probe.has("yay") {
            format!("yay -S {}", shell_quote(&package))
        } else if probe.has("paru") {
            format!("paru -S {}", shell_quote(&package))
        } else {
            format!("update the {} package with your AUR helper", package)
        };
        hint("pacman", Some(command), None)
    } else if let Some(prefix) = exe
        .parent()
        .filter(|dir| dir.file_name().is_some_and(|name| name == "bin"))
        .and_then(Path::parent)
    {
        // install.sh, or its tarball unpacked into a bin folder by hand.
        let mut command = format!(
            "curl -fsSL {} -o install.sh && sh install.sh",
            install_script_url()
        );
        if prefix != home.join(".local") {
            command.push_str(" --prefix ");
            command.push_str(&shell_quote(&prefix.to_string_lossy()));
        }
        hint("installScript", Some(command), None)
    } else {
        hint("unknown", None, Some(RELEASES_URL.into()))
    };
    // install.sh replaces the plugin folder too. Any other method leaves a
    // plugin cloned with `omarchy plugin add` to Omarchy's own updater.
    if found.method != "installScript" && plugin_dir.is_some_and(|dir| dir.join(".git").exists()) {
        found.plugin_command = Some(format!("omarchy plugin update {PLUGIN_ID}"));
    }
    found
}

/// The running binary, symlinks resolved (`skills-mcp-visualizer` → `loadglass`).
pub(crate) fn current_exe() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(std::fs::canonicalize(&exe).unwrap_or(exe))
}

pub(crate) fn plugin_dir(home: &Path) -> Option<PathBuf> {
    let dir = home.join(".config/omarchy/plugins").join(PLUGIN_ID);
    dir.join("manifest.json").is_file().then_some(dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Fake {
        owners: BTreeMap<&'static str, &'static str>,
        sync: Vec<&'static str>,
        tools: Vec<&'static str>,
    }

    impl Probe for Fake {
        fn pacman_owner(&self, path: &Path) -> Option<String> {
            self.owners
                .get(path.to_str()?)
                .map(|name| (*name).to_owned())
        }
        fn in_sync_repo(&self, package: &str) -> bool {
            self.sync.contains(&package)
        }
        fn has(&self, name: &str) -> bool {
            self.tools.contains(&name)
        }
    }

    fn detect_at(exe: &str, probe: &Fake) -> InstallHint {
        detect(Path::new(exe), Path::new("/home/u"), None, probe)
    }

    #[test]
    fn install_script_default_and_custom_prefix() {
        let hint = detect_at("/home/u/.local/bin/loadglass", &Fake::default());
        assert_eq!(hint.method, "installScript");
        assert_eq!(
            hint.command.as_deref(),
            Some(
                "curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh && sh install.sh"
            )
        );
        let custom = detect_at("/home/u/my tools/bin/loadglass", &Fake::default());
        assert!(
            custom
                .command
                .unwrap()
                .ends_with("sh install.sh --prefix '/home/u/my tools'")
        );
        let loose = detect_at("/home/u/Downloads/loadglass", &Fake::default());
        assert_eq!(loose.method, "unknown");
        assert_eq!(loose.url.as_deref(), Some(RELEASES_URL));
    }

    #[test]
    fn pacman_owns_system_installs_and_picks_the_right_tool() {
        let mut fake = Fake::default();
        fake.owners.insert("/usr/bin/loadglass", "loadglass");
        fake.sync.push("loadglass");
        let repo = detect_at("/usr/bin/loadglass", &fake);
        assert_eq!(repo.method, "pacman");
        assert_eq!(repo.command.as_deref(), Some("sudo pacman -Syu"));
        fake.sync.clear();
        fake.owners.insert("/usr/bin/loadglass", "loadglass-bin");
        fake.tools.push("paru");
        assert_eq!(
            detect_at("/usr/bin/loadglass", &fake).command.as_deref(),
            Some("paru -S loadglass-bin")
        );
        fake.tools.push("yay");
        assert_eq!(
            detect_at("/usr/bin/loadglass", &fake).command.as_deref(),
            Some("yay -S loadglass-bin")
        );
        // A binary in /usr that pacman does not own: not install.sh's either.
        let unowned = detect_at("/usr/local/bin/loadglass", &Fake::default());
        assert_eq!(unowned.method, "installScript");
        assert!(unowned.command.unwrap().contains("--prefix /usr/local"));
    }

    #[test]
    fn homebrew_source_builds_and_the_mac_app() {
        let fake = Fake::default();
        let brew = detect_at("/opt/homebrew/Cellar/loadglass/0.2.0/bin/loadglass", &fake);
        assert_eq!(brew.method, "homebrew");
        assert_eq!(brew.command.as_deref(), Some("brew upgrade loadglass"));
        let source = detect_at("/home/u/src/loadglass/target/release/loadglass", &fake);
        assert_eq!(source.method, "source");
        assert_eq!(
            source.command.as_deref(),
            Some("cd /home/u/src/loadglass && git pull && cargo build --release --locked")
        );
        let cross = detect_at(
            "/home/u/src/loadglass/target/x86_64-unknown-linux-gnu/debug/loadglass",
            &fake,
        );
        assert_eq!(cross.method, "source");
        let app = detect_at(
            "/Applications/Loadglass Desktop.app/Contents/Helpers/loadglass",
            &fake,
        );
        assert_eq!(app.method, "macosApp");
        assert_eq!(app.command, None);
        assert_eq!(app.url.as_deref(), Some(RELEASES_URL));
    }

    #[test]
    fn a_git_cloned_plugin_gets_omarchy_s_updater_unless_install_sh_covers_it() {
        let dir = std::env::temp_dir().join(format!("loadglass-plugin-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        let mut fake = Fake::default();
        fake.owners.insert("/usr/bin/loadglass", "loadglass-bin");
        let hint = detect(
            Path::new("/usr/bin/loadglass"),
            Path::new("/h"),
            Some(&dir),
            &fake,
        );
        assert_eq!(
            hint.plugin_command.as_deref(),
            Some("omarchy plugin update miguelcorderocollar.loadglass")
        );
        let script = detect(
            Path::new("/h/.local/bin/loadglass"),
            Path::new("/h"),
            Some(&dir),
            &fake,
        );
        assert_eq!(script.plugin_command, None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
