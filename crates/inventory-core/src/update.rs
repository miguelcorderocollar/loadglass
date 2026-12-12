//! New-version notices (issue #103, Phase 0: notify only).
//!
//! The CLI (`loadglass update --check`) fetches the release manifest
//! `loadglass-latest.json`, at most once a day and only when the user turned
//! the check on, and caches the outcome in
//! `$XDG_CACHE_HOME/loadglass/update.json`. Everything here is offline: the
//! manifest format, version comparison, the cache, and the rule for when a
//! surface may show "Loadglass X is available". Surfaces that link the core
//! (desktop, TUI) read the cache through [`load_cache`] and [`notice`]; the
//! Omarchy plugin asks the CLI.
//!
//! Nothing is downloaded or run: a notice only shows a link and a command.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// The repository every link and download must come from.
pub const REPOSITORY: &str = "miguelcorderocollar/loadglass";
/// The static release asset (not the REST API, which is rate limited).
pub const MANIFEST_URL: &str = "https://github.com/miguelcorderocollar/loadglass/releases/latest/download/loadglass-latest.json";
/// The latest release page, used when a manifest has no notes link.
pub const RELEASES_URL: &str = "https://github.com/miguelcorderocollar/loadglass/releases/latest";
/// The manifest is a few hundred bytes; anything larger is refused.
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
/// A check runs at most this often.
pub const CHECK_INTERVAL_SECS: i64 = 24 * 60 * 60;
/// A check that failed for a passing reason (no network, a timeout) is
/// tried again after this long instead of a day.
pub const RETRY_INTERVAL_SECS: i64 = 60 * 60;
/// Turns the check off whatever the preference says.
pub const DISABLE_ENV: &str = "LOADGLASS_NO_UPDATE_CHECK";

/// `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]`, compared by semver precedence
/// (build metadata ignored).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Version {
    /// Parses `1.2.3`, `v1.2.3`, `1.2.3-rc.1`, `1.2.3+build`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let text = text.strip_prefix('v').unwrap_or(text);
        let text = text.split_once('+').map_or(text, |(v, _)| v);
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let mut number = || -> Option<u64> {
            let part = parts.next()?;
            if part.is_empty() || part.len() > 9 || !part.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            part.parse().ok()
        };
        let (major, minor, patch) = (number()?, number()?, number()?);
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => None,
            Some(pre)
                if !pre.is_empty()
                    && pre.len() <= 40
                    && pre
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') =>
            {
                Some(pre.to_owned())
            }
            Some(_) => return None,
        };
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        self.pre.is_some()
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_pre(a, b),
            })
    }
}

fn compare_pre(a: &str, b: &str) -> Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(x), Ok(y)) => x.cmp(&y),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if order != Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// `loadglass-latest.json`, written by `tools/release_manifest.py`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub version: String,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub notes_url: String,
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub assets: Vec<ManifestAsset>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct ManifestAsset {
    /// `linux-x86_64`, `linux-aarch64`, `macos-universal`, `omarchy-plugin`.
    pub platform: String,
    pub name: String,
    #[serde(default)]
    pub sha256: String,
}

/// The release asset this build is updated from: the CLI tarball on Linux,
/// the app zip (which bundles the CLI) on macOS. `None` elsewhere.
pub fn current_platform() -> Option<&'static str> {
    platform_for(std::env::consts::OS, std::env::consts::ARCH)
}

pub fn platform_for(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("macos", _) => Some("macos-universal"),
        _ => None,
    }
}

/// Why a manifest could not be used. `code()` is stable for surfaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestError {
    TooLarge,
    Malformed(String),
}

impl ManifestError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "tooLarge",
            Self::Malformed(_) => "malformed",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Self::TooLarge => format!(
                "the release manifest is larger than {} KiB",
                MAX_MANIFEST_BYTES / 1024
            ),
            Self::Malformed(why) => format!("the release manifest is not valid: {why}"),
        }
    }
}

/// What a manifest says for this platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    /// The newest version published for `platform`, or `None` when the
    /// release is a prerelease or its asset for `platform` is not attached
    /// yet (the Mac zip arrives later than the Linux tarballs).
    pub version: Option<String>,
    pub notes_url: String,
}

/// Parses and checks a downloaded manifest.
pub fn read_manifest(bytes: &[u8], platform: Option<&str>) -> Result<Offer, ManifestError> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(ManifestError::TooLarge);
    }
    let manifest: Manifest =
        serde_json::from_slice(bytes).map_err(|e| ManifestError::Malformed(e.to_string()))?;
    let version = Version::parse(&manifest.version)
        .ok_or_else(|| ManifestError::Malformed(format!("bad version {:?}", manifest.version)))?;
    let notes_url = safe_notes_url(&manifest.notes_url).unwrap_or_else(|| RELEASES_URL.into());
    let has_asset = platform.is_some_and(|platform| {
        manifest
            .assets
            .iter()
            .any(|asset| asset.platform == platform && !asset.name.is_empty())
    });
    Ok(Offer {
        version: (!version.is_prerelease() && has_asset).then(|| display_version(&version)),
        notes_url,
    })
}

fn display_version(version: &Version) -> String {
    format!("{}.{}.{}", version.major, version.minor, version.patch)
}

/// Every link a surface may open starts here.
pub const RELEASE_PAGES: &str = "https://github.com/miguelcorderocollar/loadglass/releases/";

/// A tag or asset name: `[A-Za-z0-9._+-]+`, never `..` (so no `%`, `?`,
/// `#` or `/` either).
fn release_segment(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 100
        && !text.contains("..")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
}

/// Release notes: exactly `…/releases/latest` or `…/releases/tag/<tag>`.
pub fn safe_notes_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix(RELEASE_PAGES)?;
    let ok = rest == "latest" || rest.strip_prefix("tag/").is_some_and(release_segment);
    ok.then(|| url.to_owned())
}

/// A download: a release page as above, `…/releases/latest/download/<asset>`
/// or `…/releases/download/<tag>/<asset>`.
pub fn safe_download_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix(RELEASE_PAGES)?;
    let ok = safe_notes_url(url).is_some()
        || rest
            .strip_prefix("latest/download/")
            .is_some_and(release_segment)
        || rest
            .strip_prefix("download/")
            .and_then(|r| r.split_once('/'))
            .is_some_and(|(tag, name)| release_segment(tag) && release_segment(name));
    ok.then(|| url.to_owned())
}

/// `update.json`: the last check's outcome, so surfaces never need the
/// network to show it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCache {
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    pub checked_at: String,
    /// `ok` or `error`.
    pub status: String,
    /// The version that ran the check; a different running version checks again.
    pub current_version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    /// The newest version offered for this platform (see [`Offer`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes_url: Option<String>,
    /// `network`, `timeout`, `http`, `tooLarge`, `malformed`, `unsupported`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How this copy was installed, and the command or link that updates it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install: Option<InstallHint>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallHint {
    /// `installScript`, `pacman`, `homebrew`, `source`, `macosApp`, `unknown`.
    pub method: String,
    /// One command to run, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// A page to open instead (the macOS app), or the install steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The Omarchy plugin, when it is a git clone `install.sh` does not update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_command: Option<String>,
}

/// `$XDG_CACHE_HOME/loadglass/update.json`, else `~/.cache/…`. With a
/// `--home` sandbox (`home_given`), always inside that home.
pub fn cache_path(home: &Path, home_given: bool) -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| !home_given && path.is_absolute())
        .unwrap_or_else(|| home.join(".cache"))
        .join("loadglass/update.json")
}

/// The cache for the real home (`HOME`), for surfaces.
pub fn default_cache_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|v| !v.is_empty())?;
    Some(cache_path(Path::new(&home), false))
}

/// Reads the cache: bounded, and a broken file reads as "never checked".
pub fn load_cache(path: &Path) -> Option<UpdateCache> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Why the check is off, or `None` when it may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Disabled {
    /// The user did not turn it on (the default).
    Preference,
    /// `LOADGLASS_NO_UPDATE_CHECK` is set.
    Environment,
    /// A packager built Loadglass with `LOADGLASS_UPDATE_EXPLANATION`.
    Packager(String),
}

impl Disabled {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Preference => "preference",
            Self::Environment => "environment",
            Self::Packager(_) => "packager",
        }
    }
}

/// `LOADGLASS_NO_UPDATE_CHECK` set to anything but empty, `0` or `false`.
pub fn disabled_by_env() -> bool {
    std::env::var(DISABLE_ENV).is_ok_and(|v| {
        let v = v.trim();
        !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false")
    })
}

/// The check's state from its inputs. `packager` is the build-time
/// `LOADGLASS_UPDATE_EXPLANATION`, if any.
pub fn disabled_reason(enabled: bool, env_off: bool, packager: Option<&str>) -> Option<Disabled> {
    if let Some(text) = packager.map(str::trim).filter(|t| !t.is_empty()) {
        return Some(Disabled::Packager(text.to_owned()));
    }
    if env_off {
        return Some(Disabled::Environment);
    }
    (!enabled).then_some(Disabled::Preference)
}

/// What a surface shows, given the cache, the running version and the
/// version the user skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No check has run (or the cache is from another platform).
    Never,
    UpToDate,
    Available(String),
    /// A newer version exists but the user skipped it.
    Skipped(String),
    /// The last check failed; `code` is stable. Shown quietly, never as an error.
    Failed(String),
}

impl Status {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::UpToDate => "upToDate",
            Self::Available(_) => "available",
            Self::Skipped(_) => "skipped",
            Self::Failed(_) => "error",
        }
    }
}

pub fn status(cache: Option<&UpdateCache>, running: &str, skipped: Option<&str>) -> Status {
    let Some(cache) = cache else {
        return Status::Never;
    };
    if cache.platform.as_deref() != current_platform() && cache.status == "ok" {
        return Status::Never;
    }
    if cache.status != "ok" {
        return Status::Failed(cache.error_code.clone().unwrap_or_else(|| "network".into()));
    }
    let (Some(latest), Some(running)) = (
        cache.latest_version.as_deref().and_then(Version::parse),
        Version::parse(running),
    ) else {
        return Status::UpToDate;
    };
    // Never offer a downgrade, the same version, or a prerelease.
    if latest <= running || latest.is_prerelease() {
        return Status::UpToDate;
    }
    let latest_text = display_version(&latest);
    if skipped
        .and_then(Version::parse)
        .is_some_and(|s| s == latest)
    {
        return Status::Skipped(latest_text);
    }
    Status::Available(latest_text)
}

/// The version to announce, if any: the one surfaces call to decide
/// whether to show the line.
pub fn notice(cache: Option<&UpdateCache>, running: &str, skipped: Option<&str>) -> Option<String> {
    match status(cache, running, skipped) {
        Status::Available(version) => Some(version),
        _ => None,
    }
}

/// Seconds since the epoch for `YYYY-MM-DDTHH:MM:SSZ`.
pub fn epoch_seconds(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.splitn(3, ':').map(|p| p.parse::<i64>().ok());
    let (h, min, s) = (t.next()??, t.next()??, t.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    Some(crate::util::days_from_civil(y, m, day) * 86_400 + h * 3600 + min * 60 + s)
}

pub fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// A check is due when there is no cache, it is a day old (an hour after a
/// network failure or timeout), it is from the future, or another version
/// or platform wrote it.
pub fn is_due(cache: Option<&UpdateCache>, running: &str, now: i64) -> bool {
    let Some(cache) = cache else {
        return true;
    };
    if cache.current_version != running || cache.platform.as_deref() != current_platform() {
        return true;
    }
    let transient =
        cache.status != "ok" && matches!(cache.error_code.as_deref(), Some("network" | "timeout"));
    let interval = if transient {
        RETRY_INTERVAL_SECS
    } else {
        CHECK_INTERVAL_SECS
    };
    match epoch_seconds(&cache.checked_at) {
        Some(at) => now < at || now - at >= interval,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|| panic!("{text} parses"))
    }

    #[test]
    fn versions_parse_and_order_by_semver() {
        assert_eq!(v("v1.2.3"), v("1.2.3"));
        assert_eq!(v("1.2.3+build.5"), v("1.2.3"));
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.2") > v("1.0.0-rc.1"));
        assert!(v("1.0.0-rc.10") > v("1.0.0-rc.9"));
        assert!(v("1.0.0-beta") > v("1.0.0-alpha.1"));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "a.b.c",
            "1.2.-3",
            "1.2.3-",
            "1.2.3-<x>",
            "01x.2.3",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad} is rejected");
        }
    }

    const MANIFEST: &str = include_str!("../../../fixtures/update/loadglass-latest.json");

    #[test]
    fn manifest_offers_only_versions_with_this_platform_asset() {
        let offer = read_manifest(MANIFEST.as_bytes(), Some("linux-x86_64")).unwrap();
        assert_eq!(offer.version.as_deref(), Some("0.3.0"));
        assert!(offer.notes_url.ends_with("/releases/tag/v0.3.0"));
        // The fixture is the Linux publish: no Mac zip attached yet.
        let mac = read_manifest(MANIFEST.as_bytes(), Some("macos-universal")).unwrap();
        assert_eq!(mac.version, None);
        assert_eq!(
            read_manifest(MANIFEST.as_bytes(), None).unwrap().version,
            None
        );
    }

    #[test]
    fn manifest_rejects_prerelease_malformed_oversized_and_foreign_links() {
        let pre = r#"{"version":"0.4.0-rc.1","assets":[{"platform":"linux-x86_64","name":"x"}]}"#;
        assert_eq!(
            read_manifest(pre.as_bytes(), Some("linux-x86_64"))
                .unwrap()
                .version,
            None
        );
        assert_eq!(
            read_manifest(b"{\"version\":", Some("linux-x86_64"))
                .unwrap_err()
                .code(),
            "malformed"
        );
        assert_eq!(
            read_manifest(br#"{"version":"three"}"#, None)
                .unwrap_err()
                .code(),
            "malformed"
        );
        let big = vec![b' '; MAX_MANIFEST_BYTES as usize + 1];
        assert_eq!(read_manifest(&big, None).unwrap_err().code(), "tooLarge");
        let foreign = r#"{"version":"0.3.0","notesUrl":"https://evil.example/x","assets":[]}"#;
        assert_eq!(
            read_manifest(foreign.as_bytes(), None).unwrap().notes_url,
            RELEASES_URL
        );
    }

    #[test]
    fn only_exact_release_pages_and_downloads_are_links() {
        let base = RELEASE_PAGES;
        for good in ["latest", "tag/v0.3.0", "tag/v1.2.3-rc.1+build"] {
            let url = format!("{base}{good}");
            assert_eq!(safe_notes_url(&url), Some(url.clone()), "{good}");
            assert_eq!(safe_download_url(&url), Some(url.clone()), "{good}");
        }
        for good in [
            "latest/download/Loadglass-Desktop-macOS-universal.zip",
            "download/v0.3.0/loadglass-0.3.0-linux-x86_64.tar.gz",
        ] {
            let url = format!("{base}{good}");
            assert_eq!(safe_notes_url(&url), None, "{good} is no notes page");
            assert_eq!(safe_download_url(&url), Some(url.clone()), "{good}");
        }
        for bad in [
            "https://github.com/miguelcorderocollar/loadglass/../../evil/x",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/../../../evil",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/..",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/%2e%2e",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/%2e%2e%2fevil",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/v1?x=1",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/v1#x",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/",
            "https://github.com/miguelcorderocollar/loadglass/releases/tag/a/b",
            "https://github.com/miguelcorderocollar/loadglass/releases/latest/",
            "https://github.com/miguelcorderocollar/loadglass/issues",
            "https://github.com/miguelcorderocollar/loadglass-evil/releases/latest",
            "http://github.com/miguelcorderocollar/loadglass/releases/latest",
            "https://evil.example/x",
            "https://github.com/miguelcorderocollar/loadglass/releases/latest/download/..",
            "https://github.com/miguelcorderocollar/loadglass/releases/latest/download/%2e%2e",
            "https://github.com/miguelcorderocollar/loadglass/releases/download/v1/a/b",
            "https://github.com/miguelcorderocollar/loadglass/releases/download/../x",
        ] {
            assert_eq!(safe_notes_url(bad), None, "{bad}");
            assert_eq!(safe_download_url(bad), None, "{bad}");
        }
    }

    fn cache(latest: Option<&str>) -> UpdateCache {
        UpdateCache {
            checked_at: "2026-12-12T10:00:00Z".into(),
            status: "ok".into(),
            current_version: "0.2.0".into(),
            platform: current_platform().map(str::to_owned),
            latest_version: latest.map(str::to_owned),
            ..UpdateCache::default()
        }
    }

    #[test]
    fn status_never_offers_older_equal_or_skipped_versions() {
        assert_eq!(status(None, "0.2.0", None), Status::Never);
        let newer = cache(Some("0.3.0"));
        assert_eq!(
            notice(Some(&newer), "0.2.0", None).as_deref(),
            Some("0.3.0")
        );
        assert_eq!(status(Some(&newer), "0.3.0", None), Status::UpToDate);
        assert_eq!(status(Some(&newer), "0.4.0", None), Status::UpToDate);
        assert_eq!(
            notice(Some(&newer), "0.3.0-dev", None).as_deref(),
            Some("0.3.0")
        );
        assert_eq!(
            status(Some(&newer), "0.2.0", Some("0.3.0")),
            Status::Skipped("0.3.0".into())
        );
        // Skipping 0.3.0 does not hide 0.3.1.
        assert_eq!(
            notice(Some(&cache(Some("0.3.1"))), "0.2.0", Some("0.3.0")).as_deref(),
            Some("0.3.1")
        );
        assert_eq!(status(Some(&cache(None)), "0.2.0", None), Status::UpToDate);
        let failed = UpdateCache {
            status: "error".into(),
            error_code: Some("timeout".into()),
            ..cache(None)
        };
        assert_eq!(
            status(Some(&failed), "0.2.0", None),
            Status::Failed("timeout".into())
        );
    }

    #[test]
    fn checks_at_most_once_a_day() {
        let at = epoch_seconds("2026-12-12T10:00:00Z").unwrap();
        assert_eq!(epoch_seconds("1970-01-02T00:00:00Z"), Some(86_400));
        let c = cache(Some("0.3.0"));
        assert!(!is_due(Some(&c), "0.2.0", at + 60));
        assert!(!is_due(Some(&c), "0.2.0", at + CHECK_INTERVAL_SECS - 1));
        assert!(is_due(Some(&c), "0.2.0", at + CHECK_INTERVAL_SECS));
        assert!(is_due(Some(&c), "0.2.0", at - 10), "clock went back");
        assert!(is_due(Some(&c), "0.3.0", at + 60), "another version");
        assert!(is_due(None, "0.2.0", at));
        // No network or a timeout: an hour; a bad manifest or HTTP error: a day.
        for (code, interval) in [
            ("network", RETRY_INTERVAL_SECS),
            ("timeout", RETRY_INTERVAL_SECS),
            ("http", CHECK_INTERVAL_SECS),
            ("malformed", CHECK_INTERVAL_SECS),
        ] {
            let failed = UpdateCache {
                status: "error".into(),
                error_code: Some(code.into()),
                ..cache(None)
            };
            assert!(!is_due(Some(&failed), "0.2.0", at + interval - 1), "{code}");
            assert!(is_due(Some(&failed), "0.2.0", at + interval), "{code}");
        }
    }

    #[test]
    fn off_switches_win_in_order() {
        assert_eq!(disabled_reason(true, false, None), None);
        assert_eq!(
            disabled_reason(false, false, None),
            Some(Disabled::Preference)
        );
        assert_eq!(
            disabled_reason(true, true, None),
            Some(Disabled::Environment)
        );
        assert_eq!(
            disabled_reason(true, true, Some("Updated by pacman")),
            Some(Disabled::Packager("Updated by pacman".into()))
        );
        assert_eq!(disabled_reason(true, false, Some("  ")), None);
    }
}
