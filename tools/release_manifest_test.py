#!/usr/bin/env python3
"""Tests for release_manifest.py: python3 tools/release_manifest_test.py

The Linux publish must produce exactly fixtures/update/loadglass-latest.json,
the fixture the CLI's own tests read, so the generator and the reader cannot
drift apart.
"""

import json
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import release_manifest  # noqa: E402

FIXTURE = os.path.join(HERE, "..", "fixtures", "update", "loadglass-latest.json")


def write_sums(directory, names):
    for index, name in enumerate(names):
        digest = format(index + 1, "x") * 64
        with open(os.path.join(directory, name + ".sha256"), "w", encoding="utf-8") as handle:
            handle.write(f"{digest[:64]}  {name}\n")


LINUX = [
    "loadglass-0.3.0-x86_64-unknown-linux-gnu.tar.gz",
    "loadglass-0.3.0-aarch64-unknown-linux-gnu.tar.gz",
    "loadglass-omarchy-0.3.0.tar.gz",
]


class ReleaseManifestTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dist = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def test_linux_publish_matches_the_cli_fixture(self):
        write_sums(self.dist, LINUX)
        built = release_manifest.build("0.3.0", release_manifest.DEFAULT_REPO, [self.dist])
        with open(FIXTURE, encoding="utf-8") as handle:
            self.assertEqual(built, json.load(handle))

    def test_mac_publish_adds_the_versioned_zip_only(self):
        write_sums(self.dist, LINUX)
        mac = os.path.join(self.dist, "mac")
        os.mkdir(mac)
        write_sums(mac, ["Loadglass-Desktop-macOS-universal-0.3.0.zip",
                         "Loadglass-Desktop-macOS-universal.zip"])
        built = release_manifest.build("0.3.0", "o/r", [self.dist, mac])
        platforms = [a["platform"] for a in built["assets"]]
        self.assertEqual(platforms, ["linux-aarch64", "linux-x86_64", "macos-universal",
                                     "omarchy-plugin"])
        self.assertEqual(built["notesUrl"], "https://github.com/o/r/releases/tag/v0.3.0")

    def test_refuses_bad_versions_and_missing_linux_assets(self):
        write_sums(self.dist, ["loadglass-omarchy-0.3.0.tar.gz"])
        with self.assertRaises(ValueError):
            release_manifest.build("0.3.0", "o/r", [self.dist])
        with self.assertRaises(ValueError):
            release_manifest.build("latest", "o/r", [self.dist])
        # Assets of another version are not this release's.
        write_sums(self.dist, ["loadglass-0.2.0-x86_64-unknown-linux-gnu.tar.gz"])
        with self.assertRaises(ValueError):
            release_manifest.build("0.3.0", "o/r", [self.dist])

    def test_refuses_a_bad_digest(self):
        with open(os.path.join(self.dist, "x.sha256"), "w", encoding="utf-8") as handle:
            handle.write("nothex  loadglass-0.3.0-x86_64-unknown-linux-gnu.tar.gz\n")
        with self.assertRaises(ValueError):
            release_manifest.build("0.3.0", "o/r", [self.dist])

    def test_command_line_prints_json_and_fails_loudly(self):
        write_sums(self.dist, LINUX)
        script = os.path.join(HERE, "release_manifest.py")
        ok = subprocess.run([sys.executable, script, "--version", "v0.3.0", self.dist],
                            capture_output=True, text=True, check=False)
        self.assertEqual(ok.returncode, 0, ok.stderr)
        self.assertEqual(json.loads(ok.stdout)["tag"], "v0.3.0")
        bad = subprocess.run([sys.executable, script, "--version", "0.9.0", self.dist],
                             capture_output=True, text=True, check=False)
        self.assertEqual(bad.returncode, 1)
        self.assertIn("no Linux CLI tarball", bad.stderr)


if __name__ == "__main__":
    unittest.main()
