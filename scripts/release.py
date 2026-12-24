import argparse
import datetime
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "Cargo.toml"
LOCK = ROOT / "Cargo.lock"
CHANGELOG = ROOT / "CHANGELOG.md"
UNRELEASED = "## [Unreleased]"
VERSION_PATTERN = re.compile(r"(\d+)\.(\d+)\.(\d+)")
MANIFEST_PATTERN = re.compile(r'^(version = ")([^"]+)(")', re.MULTILINE)
LOCK_PATTERN = re.compile(r'(name = "phoenix_updater"\nversion = ")([^"]+)(")')


def read_version(path, pattern):
	match = pattern.search(path.read_text(encoding="utf-8"))

	if not match:
		raise SystemExit(f"{path.name} has no version")

	return match.group(2)


def set_version(path, pattern, version):
	text = pattern.sub(lambda match: match.group(1) + version + match.group(3), path.read_text(encoding="utf-8"), count=1)
	path.write_text(text, encoding="utf-8", newline="\n")


def to_parts(version):
	match = VERSION_PATTERN.fullmatch(version)

	if not match:
		raise SystemExit(f"invalid version: {version}")

	return tuple(int(part) for part in match.groups())


def get_next(kind, version):
	major, minor, patch = to_parts(version)
	relevant_versions = {
		"major": (major + 1, 0, 0),
		"minor": (major, minor + 1, 0),
		"patch": (major, minor, patch + 1),
	}

	return ".".join(str(part) for part in relevant_versions[kind]) if kind in relevant_versions else kind


def get_section(header):
	lines = CHANGELOG.read_text(encoding="utf-8").splitlines()
	start = next((index for index, line in enumerate(lines) if line.startswith(header)), None)

	if start is None:
		return None

	end = next((index for index in range(start + 1, len(lines)) if lines[index].startswith("## ")), len(lines))

	return "\n".join(lines[start + 1:end]).strip()


def get_notes(version):
	notes = get_section(f"## [{version}]")

	if not notes:
		raise SystemExit(f"CHANGELOG.md has no notes for {version}")

	return notes


def is_released(repository, version):
	result = subprocess.run(["gh", "api", f"repos/{repository}/releases/tags/v{version}"], capture_output=True, encoding="utf-8")

	if result.returncode == 0:
		return True

	if "HTTP 404" in result.stderr:
		return False

	raise SystemExit(f"could not check the releases: {result.stderr.strip()}")


def invoke_version(arguments):
	print(read_version(MANIFEST, MANIFEST_PATTERN))


def invoke_check(arguments):
	version = read_version(MANIFEST, MANIFEST_PATTERN)
	locked = read_version(LOCK, LOCK_PATTERN)
	to_parts(version)

	if version != locked:
		raise SystemExit(f"Cargo.toml has {version}, but Cargo.lock has {locked}")

	if get_section(UNRELEASED) is None:
		raise SystemExit("CHANGELOG.md has no [Unreleased] section")

	get_notes(version)
	print(f"{version} is ready")


def invoke_plan(arguments):
	version = read_version(MANIFEST, MANIFEST_PATTERN)
	print(f"version={version}")
	print(f"release={str(not is_released(arguments.repository, version)).lower()}")


def invoke_notes(arguments):
	print(get_notes(read_version(MANIFEST, MANIFEST_PATTERN)))


def invoke_bump(arguments):
	current = read_version(MANIFEST, MANIFEST_PATTERN)
	version = get_next(arguments.version, current)

	if to_parts(version) <= to_parts(current):
		raise SystemExit(f"{version} is not newer than {current}")

	if not get_section(UNRELEASED):
		raise SystemExit("CHANGELOG.md has nothing under [Unreleased]")

	header = f"{UNRELEASED}\n\n## [{version}] - {datetime.date.today().isoformat()}"
	CHANGELOG.write_text(CHANGELOG.read_text(encoding="utf-8").replace(UNRELEASED, header, 1), encoding="utf-8", newline="\n")
	set_version(MANIFEST, MANIFEST_PATTERN, version)
	set_version(LOCK, LOCK_PATTERN, version)
	print(version)


def main(values=None):
	parser = argparse.ArgumentParser(description="Version, changelog and release helper")
	commands = parser.add_subparsers(required=True)
	relevant_commands = {
		"version": (invoke_version, "print the current version"),
		"check": (invoke_check, "check that the version and the changelog match"),
		"plan": (invoke_plan, "print whether the current version still has to be released"),
		"notes": (invoke_notes, "print the notes of the current version"),
		"bump": (invoke_bump, "raise the version and close the [Unreleased] section"),
	}
	parsers = {}

	for name, (invoke, description) in relevant_commands.items():
		parsers[name] = commands.add_parser(name, help=description)
		parsers[name].set_defaults(invoke=invoke)

	parsers["plan"].add_argument("--repository", required=True, help="owner/name")
	parsers["bump"].add_argument("version", help="major, minor, patch or an exact version")
	arguments = parser.parse_args(values)
	arguments.invoke(arguments)

	return 0


if __name__ == "__main__":
	sys.exit(main())
