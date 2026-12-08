#!/bin/sh
# Install the loadglass CLI and its Omarchy shell plugin.
#
#   curl -fsSL https://raw.githubusercontent.com/miguelcorderocollar/loadglass/main/install.sh -o install.sh
#   less install.sh        # read it first
#   sh install.sh
#
# The installer never uses sudo, never edits shell rc files, and only touches
# the CLI binaries and this plugin's own directory. Downloads are verified
# against the published .sha256 file before anything is installed.
#
# Rename compatibility (ADR-020, kept for one release): the product was called
# skills-mcp-visualizer. The installer also links skills-mcp-visualizer and
# skills-mcp-visualizer-tui to the new binaries, and moves an Omarchy install
# of the old plugin id to the new one (see migrate_legacy_plugin below). That
# migration is the one time it edits ~/.config/omarchy/shell.json, and it
# backs the file up first.
set -eu

REPO="miguelcorderocollar/loadglass"
BIN_NAME="loadglass"
TUI_NAME="loadglass-tui"
PLUGIN_ID="miguelcorderocollar.loadglass"
LEGACY_BIN_NAME="skills-mcp-visualizer"
LEGACY_TUI_NAME="skills-mcp-visualizer-tui"
LEGACY_PLUGIN_ID="miguelcorderocollar.skills-mcp-visualizer"

version="latest"
prefix="${HOME:?HOME must be set}/.local"
from_source=0
dry_run=0
uninstall=0
activate=1
step=0
total=0
tmp_dir=""

usage() {
    cat <<EOF
Usage: install.sh [options]

Installs the $BIN_NAME CLI to <prefix>/bin and the Omarchy plugin to
~/.config/omarchy/plugins/$PLUGIN_ID/.

Options:
  --version <v>     Release to install, e.g. 0.1.0 (default: latest)
  --prefix <dir>    Install prefix for the CLI (default: ~/.local)
  --from-source     Build with cargo from this checkout instead of downloading
  --no-activate     Skip omarchy validate/rescan/enable steps
  --dry-run         Print what would happen without changing anything
  --uninstall       Remove the CLI binaries (old names too) and this plugin only
  -h, --help        Show this help
EOF
}

say() { printf '%s\n' "$*"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() {
    printf 'error: %s\n' "$1" >&2
    [ $# -gt 1 ] && printf '  fix: %s\n' "$2" >&2
    exit 1
}
step() {
    step=$((step + 1))
    printf '[%d/%d] %s\n' "$step" "$total" "$*"
}
# Run a command, or only print it under --dry-run.
run() {
    if [ "$dry_run" -eq 1 ]; then
        printf '  would run: %s\n' "$*"
    else
        "$@"
    fi
}
has() { command -v "$1" >/dev/null 2>&1; }
need() { has "$1" || die "required command '$1' not found" "$2"; }

cleanup() { if [ -n "$tmp_dir" ]; then rm -rf "$tmp_dir"; fi; }
trap cleanup EXIT
trap 'exit 130' INT TERM

while [ $# -gt 0 ]; do
    case "$1" in
        --version) [ $# -ge 2 ] || die "--version needs a value" "e.g. --version 0.1.0"; version=${2#v}; shift 2 ;;
        --version=*) version=${1#--version=}; version=${version#v}; shift ;;
        --prefix) [ $# -ge 2 ] || die "--prefix needs a directory"; prefix=$2; shift 2 ;;
        --prefix=*) prefix=${1#--prefix=}; shift ;;
        --from-source) from_source=1; shift ;;
        --no-activate) activate=0; shift ;;
        --dry-run) dry_run=1; shift ;;
        --uninstall) uninstall=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; die "unknown option: $1" "run with --help" ;;
    esac
done

case "$prefix" in /*) ;; *) die "--prefix must be an absolute path: $prefix" ;; esac
bin_dir="$prefix/bin"
bin_path="$bin_dir/$BIN_NAME"
tui_path="$bin_dir/$TUI_NAME"
plugin_dir="$HOME/.config/omarchy/plugins/$PLUGIN_ID"
legacy_bin_path="$bin_dir/$LEGACY_BIN_NAME"
legacy_tui_path="$bin_dir/$LEGACY_TUI_NAME"
legacy_plugin_dir="$HOME/.config/omarchy/plugins/$LEGACY_PLUGIN_ID"
shell_config="$HOME/.config/omarchy/shell.json"
[ "$dry_run" -eq 1 ] && say "Dry run: nothing will be changed."

# --------------------------------------------------------- rename migration
# Moves an install of the pre-rename plugin id to the new one: its bar entry
# and settings in shell.json are re-keyed to $PLUGIN_ID (after a timestamped
# backup), then the old plugin folder is removed. Idempotent: once nothing
# refers to the old id it does nothing. The caller runs it only after the new
# plugin validated.
MIGRATE_JQ='
  def is_old: (type == "object" and .id == $old) or . == $old;
  def is_new: (type == "object" and .id == $new) or . == $new;
  if ([.. | select(is_new)] | length) > 0 then
    walk(if type == "array" then map(select(is_old | not)) else . end)
  else
    walk(if type == "object" and .id == $old then .id = $new elif . == $old then $new else . end)
  end
'
migrate_legacy_plugin() {
    if [ -f "$shell_config" ] && grep -q "\"$LEGACY_PLUGIN_ID\"" "$shell_config"; then
        if ! has jq; then
            warn "jq not found; move the $LEGACY_PLUGIN_ID entry in $shell_config to $PLUGIN_ID by hand"
        elif [ "$dry_run" -eq 1 ]; then
            say "  would back up $shell_config and move $LEGACY_PLUGIN_ID settings to $PLUGIN_ID"
        else
            backup="$shell_config.pre-loadglass-$(date +%Y%m%d%H%M%S)"
            # Write through a dotfiles link, as omarchy's own config helpers do.
            target=$(readlink -f "$shell_config" 2>/dev/null) || target=""
            [ -n "$target" ] && [ -w "$(dirname "$target")" ] || target="$shell_config"
            cp -p "$shell_config" "$backup" || die "could not back up $shell_config"
            migrated=$(mktemp "$target.XXXXXX") || die "could not create a temp file beside $target"
            if ! jq -S --arg old "$LEGACY_PLUGIN_ID" --arg new "$PLUGIN_ID" "$MIGRATE_JQ" "$shell_config" >"$migrated"; then
                rm -f "$migrated"
                die "could not migrate $shell_config (left unchanged)" "move the $LEGACY_PLUGIN_ID entry to $PLUGIN_ID by hand"
            fi
            mv -f "$migrated" "$target"
            say "  moved $LEGACY_PLUGIN_ID settings to $PLUGIN_ID (backup: $backup)"
            if has omarchy-shell; then
                omarchy-shell shell reloadConfig >/dev/null 2>&1 || warn "shell config reload failed; it applies on the next shell start"
            fi
        fi
    fi
    if [ -d "$legacy_plugin_dir" ]; then
        if grep -q "\"$LEGACY_PLUGIN_ID\"" "$legacy_plugin_dir/manifest.json" 2>/dev/null; then
            say "  removing the pre-rename plugin folder $legacy_plugin_dir"
            run rm -rf "$legacy_plugin_dir"
        else
            warn "$legacy_plugin_dir is not the old plugin; leaving it"
        fi
    fi
}

# ---------------------------------------------------------------- uninstall
if [ "$uninstall" -eq 1 ]; then
    total=3
    step "Disabling plugin $PLUGIN_ID"
    if [ "$activate" -eq 1 ] && has omarchy; then
        run omarchy plugin disable "$PLUGIN_ID" || warn "omarchy plugin disable failed; continuing"
    else
        say "  skipped (--no-activate or omarchy not found)"
    fi
    step "Removing $plugin_dir"
    if [ -d "$plugin_dir" ]; then run rm -rf "$plugin_dir"; else say "  not installed"; fi
    if [ -f "$legacy_plugin_dir/manifest.json" ]; then run rm -rf "$legacy_plugin_dir"; fi
    step "Removing $bin_path"
    if [ -e "$bin_path" ]; then run rm -f "$bin_path"; else say "  not installed"; fi
    for old in "$tui_path" "$legacy_bin_path" "$legacy_tui_path"; do
        if [ -e "$old" ] || [ -L "$old" ]; then run rm -f "$old"; fi
    done
    if [ "$activate" -eq 1 ] && has omarchy-shell; then
        run omarchy-shell shell rescanPlugins || warn "plugin rescan failed"
    fi
    say "Uninstalled."
    exit 0
fi

sha256_of() {
    if has sha256sum; then sha256sum "$1" | awk '{print $1}'
    elif has shasum; then shasum -a 256 "$1" | awk '{print $1}'
    else die "no sha256 tool found" "install coreutils (sha256sum) or perl (shasum)"
    fi
}

download() { # url dest
    if has curl; then
        curl --proto '=https' --tlsv1.2 -fsSL --retry 3 -o "$2" "$1"
    elif has wget; then
        wget --https-only -q -O "$2" "$1"
    else
        die "neither curl nor wget is installed" "install curl, or use --from-source"
    fi
}

verify_checksum() { # file checksum-file
    expected=$(awk 'NR==1 {print $1}' "$2")
    actual=$(sha256_of "$1")
    [ -n "$expected" ] || die "checksum file $(basename "$2") is empty"
    if [ "$expected" != "$actual" ]; then
        die "checksum mismatch for $(basename "$1") (expected $expected, got $actual)" \
            "the download may be corrupt or tampered with; retry, and report it if it persists"
    fi
    say "  ok: $(basename "$1") $actual"
}

total=6
if [ "$dry_run" -eq 1 ]; then tmp_dir=""; work="<tmp>"; else
    tmp_dir=$(mktemp -d 2>/dev/null || mktemp -d -t smv-install)
    work=$tmp_dir
fi

# ------------------------------------------------------------ get artifacts
if [ "$from_source" -eq 1 ]; then
    repo_root=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
    [ -f "$repo_root/Cargo.toml" ] && [ -f "$repo_root/apps/omarchy/manifest.json" ] ||
        die "--from-source must run from a repository checkout" "git clone https://github.com/$REPO && sh loadglass/install.sh --from-source"
    step "Checking build tools"
    need cargo "install Rust (https://rustup.rs) or drop --from-source to download a release"
    need tar "install tar"
    step "Building CLI with cargo (release)"
    run cargo build --release --locked -p loadglass-cli -p loadglass-tui --manifest-path "$repo_root/Cargo.toml"
    new_bin="$repo_root/target/release/$BIN_NAME"
    new_tui="$repo_root/target/release/$TUI_NAME"
    step "Packaging plugin from apps/omarchy"
    plugin_version=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$repo_root/apps/omarchy/manifest.json" | head -n 1)
    run sh "$repo_root/tools/package_omarchy_plugin.sh" "$plugin_version"
    plugin_archive="$repo_root/dist/loadglass-omarchy-$plugin_version.tar.gz"
else
    step "Resolving release"
    need tar "install tar"
    has curl || has wget || die "neither curl nor wget is installed" "install curl, or use --from-source"
    case "$(uname -s)" in
        Linux) os=unknown-linux-gnu ;;
        *) die "prebuilt binaries are only published for Linux" "use --from-source with a Rust toolchain" ;;
    esac
    case "$(uname -m)" in
        x86_64|amd64) arch=x86_64 ;;
        aarch64|arm64) arch=aarch64 ;;
        *) die "unsupported architecture $(uname -m)" "use --from-source" ;;
    esac
    target="$arch-$os"
    if [ "$version" = "latest" ]; then
        if [ "$dry_run" -eq 1 ]; then version="<latest>"; else
            latest_url=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest" 2>/dev/null || true)
            version=${latest_url##*/tag/}
            version=${version#v}
            case "$version" in ''|http*) die "could not resolve the latest release" "check your network, or pass --version <x.y.z>" ;; esac
        fi
    fi
    base="https://github.com/$REPO/releases/download/v$version"
    cli_tar="$BIN_NAME-$version-$target.tar.gz"
    plugin_tar="loadglass-omarchy-$version.tar.gz"
    say "  version $version, target $target"
    step "Downloading release assets"
    for f in "$cli_tar" "$cli_tar.sha256" "$plugin_tar" "$plugin_tar.sha256"; do
        if [ "$dry_run" -eq 1 ]; then say "  would download $base/$f"; else
            download "$base/$f" "$work/$f" ||
                die "download failed: $base/$f" "check that release v$version exists for $target, or use --from-source"
        fi
    done
    step "Verifying checksums"
    if [ "$dry_run" -eq 0 ]; then
        verify_checksum "$work/$cli_tar" "$work/$cli_tar.sha256"
        verify_checksum "$work/$plugin_tar" "$work/$plugin_tar.sha256"
        mkdir "$work/cli"
        tar -xzf "$work/$cli_tar" -C "$work/cli" || die "could not extract $cli_tar"
        new_bin=$(find "$work/cli" -type f -name "$BIN_NAME" | head -n 1)
        [ -n "$new_bin" ] || die "$cli_tar does not contain $BIN_NAME"
        new_tui=$(find "$work/cli" -type f -name "$TUI_NAME" | head -n 1)
    else
        say "  would verify sha256 of both archives"; new_bin="<binary>"; new_tui="<tui>"
    fi
    plugin_archive="$work/$plugin_tar"
fi

# ------------------------------------------------------------------ install
step "Installing CLI to $bin_path and plugin to $plugin_dir"
run mkdir -p "$bin_dir"
run cp "$new_bin" "$bin_path.tmp"
run chmod 0755 "$bin_path.tmp"
run mv -f "$bin_path.tmp" "$bin_path"
# The terminal UI is optional: older archives ship only the CLI.
if [ -n "${new_tui:-}" ] && { [ "$dry_run" -eq 1 ] || [ -f "$new_tui" ]; }; then
    run cp "$new_tui" "$tui_path.tmp"
    run chmod 0755 "$tui_path.tmp"
    run mv -f "$tui_path.tmp" "$tui_path"
else
    say "  terminal UI not in this release; skipping $TUI_NAME"
fi
# Pre-rename command names, kept for one release (ADR-020). They replace the
# old binaries an earlier install left there.
run ln -sf "$BIN_NAME" "$legacy_bin_path"
if [ "$dry_run" -eq 1 ] || [ -f "$tui_path" ]; then
    run ln -sf "$TUI_NAME" "$legacy_tui_path"
fi
# Stage the plugin beside its final location, then swap it in, so a failed
# extraction never leaves a half-written plugin directory.
run mkdir -p "$(dirname "$plugin_dir")"
staged="$plugin_dir.new"
run rm -rf "$staged"
run mkdir -p "$staged"
run tar -xzf "$plugin_archive" -C "$staged"
if [ "$dry_run" -eq 0 ] && [ ! -f "$staged/manifest.json" ]; then
    rm -rf "$staged"
    die "plugin archive has no manifest.json at its root"
fi
run rm -rf "$plugin_dir"
run mv "$staged" "$plugin_dir"

# ----------------------------------------------------------------- activate
step "Activating Omarchy plugin"
if [ "$activate" -eq 0 ]; then
    say "  skipped (--no-activate)"
elif ! has omarchy; then
    say "  skipped: 'omarchy' not found; this is not an Omarchy host. The CLI is still installed."
else
    run omarchy plugin validate "$plugin_dir" ||
        die "omarchy plugin validate failed for $plugin_dir" "re-run, or report the validation output in an issue"
    migrate_legacy_plugin
    if has omarchy-shell; then
        run omarchy-shell shell rescanPlugins || warn "plugin rescan failed; run 'omarchy-shell shell rescanPlugins' after the shell starts"
    else
        say "  skipped rescan: 'omarchy-shell' not found"
    fi
    run omarchy plugin enable "$PLUGIN_ID" || warn "enable failed; run 'omarchy plugin enable $PLUGIN_ID'"
fi

# ------------------------------------------------------------------- verify
step "Checking CLI and plugin versions"
if [ "$dry_run" -eq 1 ]; then
    say "  would compare '$bin_path --version' with the plugin manifest version"
else
    "$bin_path" --version >/dev/null 2>&1 ||
        die "$bin_path --version failed" "the binary may not match this system; try --from-source"
    cli_version=$("$bin_path" --version 2>/dev/null | awk '{print $NF}')
    plugin_version=$(sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$plugin_dir/manifest.json" | head -n 1)
    if [ "$cli_version" = "$plugin_version" ]; then
        say "  ok: CLI $cli_version, plugin $plugin_version"
    else
        warn "CLI version ($cli_version) differs from plugin version ($plugin_version); reinstall both from the same release"
    fi
    case ":$PATH:" in
        *":$bin_dir:"*) ;;
        *) warn "$bin_dir is not on PATH. Add it in your shell profile, or set the plugin's cliPath setting to $bin_path" ;;
    esac
fi

say "Done."
