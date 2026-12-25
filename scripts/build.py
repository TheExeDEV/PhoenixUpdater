import pathlib
import platform
import shutil
import subprocess
import sys
import tarfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = ROOT / "target"
OUTPUT = ROOT / "dist"
PROGRAM = "PhoenixUpdater"


def build_target(target):
	subprocess.run(["rustup", "target", "add", target], check=True, cwd=ROOT)
	subprocess.run(["cargo", "build", "--release", "--locked", "--target", target], check=True, cwd=ROOT)

	return TARGET / target / "release" / PROGRAM


def make_archive(program, name):
	archive = OUTPUT / name

	with tarfile.open(archive, "w:gz") as file:
		file.add(program, arcname=PROGRAM)

	return archive


def build_windows():
	subprocess.run(["cargo", "build", "--release", "--locked"], check=True, cwd=ROOT)
	program = TARGET / "release" / f"{PROGRAM}.exe"

	return program, pathlib.Path(shutil.copy2(program, OUTPUT))


def build_linux():
	program = build_target("x86_64-unknown-linux-musl")

	return program, make_archive(program, f"{PROGRAM}-linux-x64.tar.gz")


def build_macos():
	programs = [build_target("aarch64-apple-darwin"), build_target("x86_64-apple-darwin")]
	program = TARGET / "release" / PROGRAM
	program.parent.mkdir(parents=True, exist_ok=True)
	subprocess.run(["lipo", "-create", "-output", program, *programs], check=True)
	subprocess.run(["codesign", "--force", "--sign", "-", program], check=True)

	return program, make_archive(program, f"{PROGRAM}-macos.tar.gz")


relevant_systems = {
	"Windows": build_windows,
	"Linux": build_linux,
	"Darwin": build_macos,
}


def main():
	OUTPUT.mkdir(exist_ok=True)
	program, asset = relevant_systems[platform.system()]()
	subprocess.run([program, "help"], check=True)
	print(f"{asset.relative_to(ROOT).as_posix()}: {asset.stat().st_size} bytes")

	return 0


if __name__ == "__main__":
	sys.exit(main())
