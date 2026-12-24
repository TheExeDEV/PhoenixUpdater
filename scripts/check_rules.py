import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FOLDERS = ("src", "tests", "scripts")
MAX_WIDTH = 140
TAB_WIDTH = 4
relevant_comments = {
	".rs": re.compile(r"^\s*(//|/\*)|[;{},)]\s*//"),
	".py": re.compile(r"^\s*#"),
}


def find_problems(name, content):
	comment = relevant_comments[pathlib.PurePath(name).suffix]
	problems = []

	if b"\r" in content:
		problems.append(f"{name}: line endings must be LF")

	if not content.endswith(b"\n") or content.endswith(b"\n\n"):
		problems.append(f"{name}: must end with a single newline")

	for number, line in enumerate(content.decode("utf-8").splitlines(), 1):
		relevant_problems = {
			"no comments in code": comment.search(line),
			"indent with tabs": line.startswith(" "),
			"trailing whitespace": line != line.rstrip(),
			f"longer than {MAX_WIDTH} characters": len(line.expandtabs(TAB_WIDTH)) > MAX_WIDTH,
		}
		problems.extend(f"{name}:{number}: {problem}" for problem, is_found in relevant_problems.items() if is_found)

	return problems


def main():
	files = [file for folder in FOLDERS for file in sorted((ROOT / folder).rglob("*")) if file.suffix in relevant_comments]
	problems = [problem for file in files for problem in find_problems(file.relative_to(ROOT).as_posix(), file.read_bytes())]
	print("\n".join(problems) or f"{len(files)} files follow the rules")

	return 1 if problems else 0


if __name__ == "__main__":
	sys.exit(main())
