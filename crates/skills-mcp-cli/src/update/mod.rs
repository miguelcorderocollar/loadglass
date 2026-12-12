//! `loadglass update` and `loadglass version` (issue #103, Phase 0).
//!
//! Notify only: the check reads one static release asset and says which
//! command updates this install. It never downloads a release, replaces a
//! file, or runs anything. Off until the user turns it on; at most once a
//! day; a failed check is cached as "couldn't check" and never an error.

mod fetch;
mod install;

use crate::args::{UpdateArgs, VersionArgs};
use crate::util::atomic_write;
use fetch::FetchError;
use inventory_core::update::{
    self, Disabled, InstallHint, MANIFEST_URL, Status, UpdateCache, current_platform,
};
use inventory_core::{SCHEMA_VERSION, UpdatePrefs, load_update_prefs, save_update_prefs};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Set at build time by packagers whose package manager owns updates.
const PACKAGER_EXPLANATION: Option<&str> = option_env!("LOADGLASS_UPDATE_EXPLANATION");
/// Points the check at another manifest (a mirror, or a test server).
const URL_ENV: &str = "LOADGLASS_UPDATE_MANIFEST_URL";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionReport {
    version: &'static str,
    schema_version: u8,
}

pub(crate) fn run_version(args: VersionArgs) -> Result<(), String> {
    if args.json {
        let report = VersionReport {
            version: VERSION,
            schema_version: SCHEMA_VERSION,
        };
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|e| e.to_string())?
        );
    } else {
        println!("loadglass {VERSION} (snapshot schema {SCHEMA_VERSION})");
    }
    Ok(())
}

/// `update --json`: everything a surface needs to draw one line.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
struct UpdateReport {
    current_version: &'static str,
    schema_version: u8,
    /// The check may run (turned on, and no off switch).
    enabled: bool,
    /// `preference`, `environment`, or `packager`, when it may not.
    #[serde(skip_serializing_if = "Option::is_none")]
    disabled_reason: Option<&'static str>,
    /// The packager's words, with `disabledReason: packager`.
    #[serde(skip_serializing_if = "Option::is_none")]
    explanation: Option<String>,
    /// `never`, `upToDate`, `available`, `skipped`, `error`, `disabled`.
    status: &'static str,
    /// This command contacted GitHub (false: the cached result).
    checked_now: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    checked_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    notes_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    skipped_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    platform: Option<&'static str>,
    install: InstallHint,
    config_path: String,
    cache_path: String,
}

/// Where things live for this run: `--home` keeps both inside the sandbox.
struct Paths {
    home: PathBuf,
    home_given: bool,
    cache: PathBuf,
}

fn paths(args: &UpdateArgs) -> Result<Paths, String> {
    let home_given = args.home.is_some();
    let home = match &args.home {
        // A relative --home means the same directory as in other commands.
        Some(home) => crate::util::absolutize(home, &std::env::current_dir().unwrap_or_default()),
        None => std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or("HOME is not set; pass --home")?,
    };
    let cache = update::cache_path(&home, home_given);
    Ok(Paths {
        home,
        home_given,
        cache,
    })
}

pub(crate) fn run_update(args: UpdateArgs) -> Result<(), String> {
    let paths = paths(&args)?;
    let prefs_home = paths.home_given.then_some(paths.home.as_path());
    let (config_path, mut prefs) = load_update_prefs(prefs_home)?;
    let mut changed = false;
    if args.enable_check {
        if let Some(text) = PACKAGER_EXPLANATION.filter(|t| !t.trim().is_empty()) {
            return Err(format!(
                "this build does not check for new versions: {}",
                text.trim()
            ));
        }
        if !prefs.check {
            // The first check runs right away, not a day after an old one.
            let _ = std::fs::remove_file(&paths.cache);
        }
        prefs.check = true;
        changed = true;
    }
    if args.disable_check {
        prefs.check = false;
        changed = true;
    }
    if let Some(version) = &args.skip {
        let parsed = update::Version::parse(version)
            .ok_or_else(|| format!("`{version}` is not a version such as 0.3.0"))?;
        prefs.skip_version = Some(format!(
            "{}.{}.{}",
            parsed.major, parsed.minor, parsed.patch
        ));
        changed = true;
    }
    if args.unskip {
        prefs.skip_version = None;
        changed = true;
    }
    if changed {
        save_update_prefs(prefs_home, &prefs)?;
    }
    let disabled =
        update::disabled_reason(prefs.check, update::disabled_by_env(), PACKAGER_EXPLANATION);
    let mut checked_now = false;
    if args.check && disabled.is_none() {
        let url = std::env::var(URL_ENV)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| MANIFEST_URL.to_owned());
        let probe = install::System;
        checked_now = check_if_due(
            &paths.cache,
            VERSION,
            update::now_seconds(),
            &|| install_hint(&paths, &probe),
            &|| fetch::fetch(&url),
        );
    }
    let report = report(&paths, &config_path, &prefs, disabled, checked_now);
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        print_human(&report, changed);
    }
    Ok(())
}

fn install_hint(paths: &Paths, probe: &dyn install::Probe) -> InstallHint {
    let plugin = install::plugin_dir(&paths.home);
    match install::current_exe() {
        Some(exe) => install::detect(&exe, &paths.home, plugin.as_deref(), probe),
        None => InstallHint {
            method: "unknown".into(),
            url: Some(update::RELEASES_URL.into()),
            ..InstallHint::default()
        },
    }
}

/// Runs the check when it is due and writes the cache. Returns whether it
/// contacted the network. Never fails: a broken cache write only means the
/// next run checks again.
fn check_if_due(
    cache_path: &Path,
    running: &str,
    now: i64,
    install: &dyn Fn() -> InstallHint,
    fetch: &dyn Fn() -> Result<Vec<u8>, FetchError>,
) -> bool {
    let cached = update::load_cache(cache_path);
    if !update::is_due(cached.as_ref(), running, now) {
        return false;
    }
    let platform = current_platform();
    let mut entry = UpdateCache {
        checked_at: inventory_core::now_rfc3339(),
        status: "ok".into(),
        current_version: running.into(),
        platform: platform.map(str::to_owned),
        install: Some(install()),
        ..UpdateCache::default()
    };
    let outcome = match platform {
        None => Err((
            "unsupported".to_owned(),
            format!(
                "no release is published for {}-{}",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        )),
        Some(platform) => fetch()
            .map_err(|e| (e.code().to_owned(), e.message()))
            .and_then(|bytes| {
                update::read_manifest(&bytes, Some(platform))
                    .map_err(|e| (e.code().to_owned(), e.message()))
            }),
    };
    match outcome {
        Ok(offer) => {
            entry.latest_version = offer.version;
            entry.notes_url = Some(offer.notes_url);
        }
        Err((code, message)) => {
            entry.status = "error".into();
            entry.error_code = Some(code);
            entry.error = Some(message);
        }
    }
    if let Ok(text) = serde_json::to_vec_pretty(&entry) {
        let _ = atomic_write(cache_path, &text);
    }
    true
}

fn report(
    paths: &Paths,
    config_path: &Path,
    prefs: &UpdatePrefs,
    disabled: Option<Disabled>,
    checked_now: bool,
) -> UpdateReport {
    let cache = update::load_cache(&paths.cache);
    let status = update::status(cache.as_ref(), VERSION, prefs.skip_version.as_deref());
    let install = install_hint(paths, &install::System);
    let (status_code, latest) = match (&disabled, &status) {
        (Some(_), _) => ("disabled", None),
        (None, Status::Available(v) | Status::Skipped(v)) => (status.code(), Some(v.clone())),
        (None, _) => (status.code(), None),
    };
    let failed = matches!(status, Status::Failed(_)) && disabled.is_none();
    UpdateReport {
        current_version: VERSION,
        schema_version: SCHEMA_VERSION,
        enabled: disabled.is_none(),
        disabled_reason: disabled.as_ref().map(Disabled::code),
        explanation: match &disabled {
            Some(Disabled::Packager(text)) => Some(text.clone()),
            _ => None,
        },
        status: status_code,
        checked_now,
        checked_at: cache
            .as_ref()
            .filter(|_| disabled.is_none())
            .map(|c| c.checked_at.clone()),
        notes_url: latest
            .as_ref()
            .and(cache.as_ref())
            .and_then(|c| c.notes_url.as_deref())
            .and_then(update::safe_notes_url),
        latest_version: latest,
        skipped_version: prefs.skip_version.clone(),
        error_code: cache
            .as_ref()
            .filter(|_| failed)
            .and_then(|c| c.error_code.clone()),
        error: cache
            .as_ref()
            .filter(|_| failed)
            .and_then(|c| c.error.clone()),
        platform: current_platform(),
        install,
        config_path: config_path.display().to_string(),
        cache_path: paths.cache.display().to_string(),
    }
}

fn how_to_update(install: &InstallHint) -> Vec<String> {
    let mut lines = Vec::new();
    match (&install.command, &install.url) {
        (Some(command), _) => lines.push(format!("  Update:     {command}")),
        (None, Some(url)) => lines.push(format!("  Download:   {url}")),
        (None, None) => {}
    }
    if let Some(command) = &install.plugin_command {
        lines.push(format!("  Plugin:     {command}"));
    }
    lines
}

fn print_human(report: &UpdateReport, changed: bool) {
    if changed {
        println!("Saved to {}.", report.config_path);
    }
    match report.disabled_reason {
        Some("packager") => {
            println!(
                "This build does not check for new versions: {}",
                report.explanation.as_deref().unwrap_or_default()
            );
            return;
        }
        Some("environment") => {
            println!(
                "New-version checks are off ({} is set).",
                update::DISABLE_ENV
            );
            return;
        }
        Some(_) => {
            println!(
                "New-version checks are off. Turn them on with `loadglass update --enable-check`."
            );
            println!("Loadglass {} is installed.", report.current_version);
            return;
        }
        None => {}
    }
    let latest = report.latest_version.as_deref().unwrap_or_default();
    match report.status {
        "available" => {
            println!(
                "Loadglass {latest} is available (you have {}).",
                report.current_version
            );
            if let Some(url) = &report.notes_url {
                println!("  What's new: {url}");
            }
            for line in how_to_update(&report.install) {
                println!("{line}");
            }
            println!("  Skip it:    loadglass update --skip {latest}");
        }
        "skipped" => println!(
            "Loadglass {latest} is available; you chose to skip it (`loadglass update --unskip` to see it again)."
        ),
        "upToDate" => println!(
            "Loadglass {} is up to date (checked {}).",
            report.current_version,
            report.checked_at.as_deref().unwrap_or("now")
        ),
        "error" => println!(
            "Couldn't check for a new version ({}). Loadglass tries again later.",
            report.error.as_deref().unwrap_or("unknown error")
        ),
        _ => println!("Checks are on; none has run yet. Run `loadglass update --check`."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    const MANIFEST: &[u8] = include_bytes!("../../../../fixtures/update/loadglass-latest.json");

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("loadglass-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hint() -> InstallHint {
        InstallHint {
            method: "installScript".into(),
            command: Some("sh install.sh".into()),
            ..InstallHint::default()
        }
    }

    fn run(
        cache: &Path,
        running: &str,
        now: i64,
        body: Result<&[u8], FetchError>,
    ) -> (bool, usize) {
        let calls = Cell::new(0);
        let fetched = check_if_due(cache, running, now, &hint, &|| {
            calls.set(calls.get() + 1);
            body.clone().map(<[u8]>::to_vec)
        });
        (fetched, calls.get())
    }

    fn now() -> i64 {
        update::now_seconds()
    }

    #[test]
    fn newer_release_is_cached_and_announced_once_a_day() {
        let dir = temp("newer");
        let cache = dir.join("update.json");
        assert_eq!(run(&cache, "0.2.0", now(), Ok(MANIFEST)), (true, 1));
        let saved = update::load_cache(&cache).expect("cache written");
        assert_eq!(saved.status, "ok");
        assert_eq!(saved.install, Some(hint()));
        // Linux runners see 0.3.0; a Mac without its zip attached sees none.
        let expected = (current_platform() != Some("macos-universal")).then(|| "0.3.0".to_owned());
        assert_eq!(saved.latest_version, expected);
        if current_platform().is_some_and(|p| p.starts_with("linux")) {
            assert_eq!(
                update::notice(Some(&saved), "0.2.0", None).as_deref(),
                Some("0.3.0")
            );
        }
        // Within a day: no second request.
        assert_eq!(run(&cache, "0.2.0", now() + 3600, Ok(MANIFEST)), (false, 0));
        // A day later: checks again.
        assert_eq!(
            run(
                &cache,
                "0.2.0",
                now() + update::CHECK_INTERVAL_SECS + 5,
                Ok(MANIFEST)
            ),
            (true, 1)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn equal_older_and_prerelease_manifests_offer_nothing() {
        let dir = temp("older");
        let cache = dir.join("update.json");
        run(&cache, "0.3.0", now(), Ok(MANIFEST));
        let saved = update::load_cache(&cache).unwrap();
        assert_eq!(
            update::status(Some(&saved), "0.3.0", None),
            Status::UpToDate
        );
        assert_eq!(update::notice(Some(&saved), "0.4.0", None), None);
        let pre = br#"{"version":"9.0.0-rc.1","assets":[{"platform":"linux-x86_64","name":"a"},{"platform":"linux-aarch64","name":"b"},{"platform":"macos-universal","name":"c"}]}"#;
        let _ = std::fs::remove_file(&cache);
        run(&cache, "0.2.0", now(), Ok(pre));
        assert_eq!(update::load_cache(&cache).unwrap().latest_version, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failures_are_cached_quietly_with_a_stable_code() {
        let dir = temp("fail");
        let cache = dir.join("update.json");
        for (error, code) in [
            (FetchError::Network("dns".into()), "network"),
            (FetchError::Timeout, "timeout"),
            (FetchError::Http(404), "http"),
            (FetchError::TooLarge, "tooLarge"),
        ] {
            let _ = std::fs::remove_file(&cache);
            assert_eq!(run(&cache, "0.2.0", now(), Err(error)), (true, 1));
            let saved = update::load_cache(&cache).unwrap();
            if current_platform().is_some() {
                assert_eq!(saved.status, "error");
                assert_eq!(saved.error_code.as_deref(), Some(code));
                assert_eq!(
                    update::status(Some(&saved), "0.2.0", None),
                    Status::Failed(code.into())
                );
            }
            // No retry storm while offline: an hour after no network or a
            // timeout, a day after anything else.
            assert_eq!(run(&cache, "0.2.0", now() + 60, Ok(MANIFEST)), (false, 0));
            if current_platform().is_some() {
                let transient = matches!(code, "network" | "timeout");
                let hour = now() + update::RETRY_INTERVAL_SECS + 5;
                assert_eq!(
                    run(&cache, "0.2.0", hour, Ok(MANIFEST)).0,
                    transient,
                    "{code}"
                );
            }
        }
        let _ = std::fs::remove_file(&cache);
        run(&cache, "0.2.0", now(), Ok(b"<html>not json</html>"));
        if current_platform().is_some() {
            assert_eq!(
                update::load_cache(&cache).unwrap().error_code.as_deref(),
                Some("malformed")
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_platform_asset_is_not_announced() {
        let dir = temp("platform");
        let cache = dir.join("update.json");
        let only_plugin =
            br#"{"version":"0.3.0","assets":[{"platform":"omarchy-plugin","name":"p"}]}"#;
        run(&cache, "0.2.0", now(), Ok(only_plugin));
        let saved = update::load_cache(&cache).unwrap();
        assert_eq!(saved.latest_version, None);
        assert_eq!(update::notice(Some(&saved), "0.2.0", None), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn args(home: &Path, extra: &[&str]) -> UpdateArgs {
        use clap::Parser;
        let mut argv = vec!["loadglass", "update", "--home", home.to_str().unwrap()];
        argv.extend_from_slice(extra);
        let cli = crate::args::Cli::try_parse_from(argv).expect("update args parse");
        match cli.command {
            crate::args::Command::Update(args) => *args,
            _ => panic!("expected update"),
        }
    }

    #[test]
    fn preference_is_off_by_default_and_the_cli_switches_it() {
        let home = temp("prefs");
        let paths = paths(&args(&home, &[])).unwrap();
        assert_eq!(paths.cache, home.join(".cache/loadglass/update.json"));
        let (config, prefs) = load_update_prefs(Some(&home)).unwrap();
        assert!(!prefs.check);
        let disabled = update::disabled_reason(prefs.check, false, None);
        let report = report(&paths, &config, &prefs, disabled, false);
        assert!(!report.enabled);
        assert_eq!(report.status, "disabled");
        assert_eq!(report.disabled_reason, Some("preference"));
        // A check while off never touches the network or the cache.
        run_update(args(&home, &["--check", "--json"])).unwrap();
        assert!(!paths.cache.exists());

        run_update(args(&home, &["--enable-check", "--skip", "v0.3.0"])).unwrap();
        let (_, prefs) = load_update_prefs(Some(&home)).unwrap();
        assert!(prefs.check);
        assert_eq!(prefs.skip_version.as_deref(), Some("0.3.0"));
        assert!(run_update(args(&home, &["--skip", "soon"])).is_err());
        run_update(args(&home, &["--disable-check", "--unskip"])).unwrap();
        assert_eq!(
            load_update_prefs(Some(&home)).unwrap().1,
            UpdatePrefs::default()
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn report_shows_a_skipped_version_as_skipped() {
        let home = temp("skip");
        let paths = paths(&args(&home, &[])).unwrap();
        let entry = UpdateCache {
            checked_at: inventory_core::now_rfc3339(),
            status: "ok".into(),
            current_version: VERSION.into(),
            platform: current_platform().map(str::to_owned),
            latest_version: Some("99.0.0".into()),
            notes_url: Some(
                "https://github.com/miguelcorderocollar/loadglass/releases/tag/v99.0.0".into(),
            ),
            install: Some(hint()),
            ..UpdateCache::default()
        };
        atomic_write(&paths.cache, &serde_json::to_vec(&entry).unwrap()).unwrap();
        let mut prefs = UpdatePrefs {
            check: true,
            skip_version: None,
        };
        let config = home.join("config.toml");
        if current_platform().is_none() {
            return;
        }
        let available = report(&paths, &config, &prefs, None, false);
        assert_eq!(available.status, "available");
        assert_eq!(available.latest_version.as_deref(), Some("99.0.0"));
        assert!(available.notes_url.unwrap().ends_with("v99.0.0"));
        prefs.skip_version = Some("99.0.0".into());
        let skipped = report(&paths, &config, &prefs, None, false);
        assert_eq!(skipped.status, "skipped");
        let off = report(&paths, &config, &prefs, Some(Disabled::Environment), false);
        assert_eq!(off.status, "disabled");
        assert_eq!(off.latest_version, None);
        let _ = std::fs::remove_dir_all(&home);
    }
}
