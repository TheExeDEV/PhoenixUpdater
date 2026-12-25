import contextlib
import io
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

import check_rules
import release

MANIFEST = '[package]\nname = "phoenix_updater"\nversion = "0.0.1"\n\n[dependencies]\ntar = { version = "0.4.47" }\n'
LOCK = '[[package]]\nname = "other"\nversion = "0.0.1"\n\n[[package]]\nname = "phoenix_updater"\nversion = "0.0.1"\n'
CHANGELOG = "# Changelog\n\n## [Unreleased]\n\n### Fixed\n\n- New fix\n\n## [0.0.1] - 2026-12-24\n\n### Added\n\n- First release\n"


class ReleaseTest(unittest.TestCase):
	def setUp(self):
		folder = tempfile.TemporaryDirectory()
		self.addCleanup(folder.cleanup)
		self.files = {}

		for name, file, content in (
			("MANIFEST", "Cargo.toml", MANIFEST),
			("LOCK", "Cargo.lock", LOCK),
			("CHANGELOG", "CHANGELOG.md", CHANGELOG),
		):
			self.files[name] = pathlib.Path(folder.name) / file
			self.files[name].write_text(content, encoding="utf-8", newline="\n")
			patcher = mock.patch.object(release, name, self.files[name])
			patcher.start()
			self.addCleanup(patcher.stop)

	def invoke(self, *arguments):
		output = io.StringIO()

		with contextlib.redirect_stdout(output):
			release.main(list(arguments))

		return output.getvalue().strip()

	def invoke_plan(self, code, message=""):
		result = subprocess.CompletedProcess([], code, "", message)

		with mock.patch.object(release.subprocess, "run", return_value=result) as run:
			output = self.invoke("plan", "--repository", "owner/name")

		self.assertEqual(run.call_args.args[0], ["gh", "api", "repos/owner/name/releases/tags/v0.0.1"])

		return output

	def test_releases_only_new_versions(self):
		self.assertEqual(self.invoke_plan(1, "gh: Not Found (HTTP 404)"), "version=0.0.1\nrelease=true")
		self.assertEqual(self.invoke_plan(0), "version=0.0.1\nrelease=false")

	def test_does_not_release_when_github_fails(self):
		with self.assertRaises(SystemExit):
			self.invoke_plan(1, "gh: Server Error (HTTP 502)")

	def test_notes_contain_only_the_current_version(self):
		self.assertEqual(self.invoke("notes"), "### Added\n\n- First release")

	def test_bump_updates_every_file(self):
		self.assertEqual(self.invoke("bump", "patch"), "0.0.2")
		self.assertEqual(self.invoke("version"), "0.0.2")
		self.assertEqual(self.invoke("notes"), "### Fixed\n\n- New fix")
		self.assertEqual(self.invoke("check"), "0.0.2 is ready")
		self.assertIn('name = "other"\nversion = "0.0.1"', self.files["LOCK"].read_text(encoding="utf-8"))
		self.assertIn('tar = { version = "0.4.47" }', self.files["MANIFEST"].read_text(encoding="utf-8"))

		with self.assertRaises(SystemExit):
			self.invoke("bump", "patch")

	def test_bump_calculates_versions(self):
		versions = [release.get_next(kind, "1.2.9") for kind in ("major", "minor", "patch", "3.0.0")]
		self.assertEqual(versions, ["2.0.0", "1.3.0", "1.2.10", "3.0.0"])

	def test_bump_rejects_bad_versions(self):
		for version in ("0.0.1", "0.0.0", "latest", "1.0"):
			with self.subTest(version), self.assertRaises(SystemExit):
				self.invoke("bump", version)

	def test_check_finds_mismatches(self):
		self.assertEqual(self.invoke("check"), "0.0.1 is ready")

		for name, old, new in (
			("LOCK", 'phoenix_updater"\nversion = "0.0.1"', 'phoenix_updater"\nversion = "0.0.2"'),
			("CHANGELOG", "## [0.0.1]", "## [0.0.0]"),
			("CHANGELOG", "## [Unreleased]", "## Later"),
		):
			original = self.files[name].read_text(encoding="utf-8")
			self.files[name].write_text(original.replace(old, new), encoding="utf-8", newline="\n")

			with self.subTest(new), self.assertRaises(SystemExit):
				self.invoke("check")

			self.files[name].write_text(original, encoding="utf-8", newline="\n")


class RulesTest(unittest.TestCase):
	def test_finds_style_problems(self):
		self.assertEqual(check_rules.find_problems("a.rs", b'fn a()\n{\n\tb("https://c");\n}\n'), [])

		for content in (b"// a\n", b"a(); // b\n", b"  a();\n", b"a(); \n", b"a();\r\n", b"a();", b"a();\n\n", b"a" * 141 + b"\n"):
			with self.subTest(content):
				self.assertNotEqual(check_rules.find_problems("a.rs", content), [])


class RepositoryTest(unittest.TestCase):
	def test_required_checks_exist_in_workflows(self):
		ruleset = json.loads((ROOT / ".github/rulesets/master.json").read_text(encoding="utf-8"))
		checks = next(rule for rule in ruleset["rules"] if rule["type"] == "required_status_checks")
		contexts = {check["context"] for check in checks["parameters"]["required_status_checks"]}
		self.assertEqual(contexts, {"build (windows-latest)", "project rules"})
		build = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
		self.assertIn("name: build (${{ matrix.os }})", build)
		self.assertIn("os: [windows-latest, ", build)
		self.assertIn("name: project rules", (ROOT / ".github/workflows/pull-request.yml").read_text(encoding="utf-8"))


if __name__ == "__main__":
	unittest.main()
