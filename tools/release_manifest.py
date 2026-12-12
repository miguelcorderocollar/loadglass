#!/usr/bin/env python3
"""Write loadglass-latest.json, the manifest `loadglass update --check` reads.

    python3 tools/release_manifest.py --version 0.3.0 DIR [DIR...] > loadglass-latest.json

Every DIR is searched for the release's `*.sha256` files (one
`<sha256>  <file name>` line each, as tools/package_*.sh write them). Known
asset names become manifest entries; anything else is ignored, so the
version-free copy of the Mac zip and the manifest itself never count.

The `publish` job runs it over the Linux tarballs and the plugin; the
`publish-macos` job runs it again over the release's checksums plus the Mac
zip and replaces the manifest, so Mac users are told about a version only
once its zip is attached. Pure standard library; no network.
"""

import argparse
import json
import os
import re
import sys

DEFAULT_REPO = "miguelcorderocollar/loadglass"
SCHEMA_VERSION = 3
VERSION = re.compile(r"^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$")
SHA256 = re.compile(r"^[0-9a-f]{64}$")


def platform_of(name, version):
    """The manifest platform for a release asset name, or None."""
    v = re.escape(version)
    patterns = [
        (rf"^loadglass-{v}-x86_64-unknown-linux-gnu\.tar\.gz$", "linux-x86_64"),
        (rf"^loadglass-{v}-aarch64-unknown-linux-gnu\.tar\.gz$", "linux-aarch64"),
        (rf"^loadglass-omarchy-{v}\.tar\.gz$", "omarchy-plugin"),
        (rf"^Loadglass-Desktop-macOS-universal-{v}\.zip$", "macos-universal"),
    ]
    for pattern, platform in patterns:
        if re.match(pattern, name):
            return platform
    return None


def read_checksums(directories):
    """{file name: sha256} from every *.sha256 file in the directories."""
    sums = {}
    for directory in directories:
        for entry in sorted(os.listdir(directory)):
            if not entry.endswith(".sha256"):
                continue
            with open(os.path.join(directory, entry), encoding="utf-8") as handle:
                for line in handle:
                    parts = line.split()
                    if len(parts) != 2:
                        continue
                    digest, name = parts[0].lower(), parts[1].lstrip("*")
                    if not SHA256.match(digest):
                        raise ValueError(f"{entry}: not a sha256 digest: {parts[0]!r}")
                    if sums.get(name, digest) != digest:
                        raise ValueError(f"{name}: two different checksums")
                    sums[name] = digest
    return sums


def build(version, repo, directories):
    if not VERSION.match(version):
        raise ValueError(f"not a release version: {version!r}")
    assets = []
    for name, digest in sorted(read_checksums(directories).items()):
        platform = platform_of(name, version)
        if platform:
            assets.append({"platform": platform, "name": name, "sha256": digest})
    platforms = [a["platform"] for a in assets]
    if len(set(platforms)) != len(platforms):
        raise ValueError("more than one asset for a platform")
    if not any(p.startswith("linux-") for p in platforms):
        raise ValueError(f"no Linux CLI tarball for {version} in {', '.join(directories)}")
    assets.sort(key=lambda a: a["platform"])
    return {
        "version": version,
        "tag": f"v{version}",
        "notesUrl": f"https://github.com/{repo}/releases/tag/v{version}",
        "schemaVersion": SCHEMA_VERSION,
        "assets": assets,
    }


def main(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--version", required=True, help="release version without the v")
    parser.add_argument("--repo", default=DEFAULT_REPO, help="owner/name for the notes link")
    parser.add_argument("dirs", nargs="+", help="directories holding the *.sha256 files")
    args = parser.parse_args(argv)
    try:
        manifest = build(args.version.removeprefix("v"), args.repo, args.dirs)
    except (OSError, ValueError) as error:
        print(f"release_manifest: {error}", file=sys.stderr)
        return 1
    sys.stdout.write(json.dumps(manifest, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
