# Contributing to PhoenixUpdater

Bug reports, ideas and pull requests are welcome.

## Reporting a bug or asking for a feature

Open an [issue](https://github.com/TheExeDEV/PhoenixUpdater/issues/new/choose) and pick a template. Security problems go through a private report, see [SECURITY.md](SECURITY.md).

## Building and testing

You need Windows, macOS or Linux, [Rust](https://rustup.rs) 1.100 or newer and Python 3.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
python scripts/check_rules.py
python -m unittest discover -s tests
```

The tests work offline and do not need Discord. Every change in behavior needs a test.

## Code style

- One folder per layer: `Core/` for files, downloads and formats, `Features/` for the operations, `Platforms/` for everything that differs between systems, `Contracts.rs` for the shared types
- `snake_case` names, functions start with a verb, files are `PascalCase`
- `result<T>` for anything that can fail
- No comments in code, names explain it
- Tabs, Allman braces, explicit types, at most 140 characters per line
- UTF-8 with LF line endings

`cargo fmt` does not support this brace style in stable Rust, so do not run it on the project.

## Pull requests

1. Create a branch from `master`
2. Make the change with its tests and add a line under `## [Unreleased]` in [CHANGELOG.md](CHANGELOG.md)
3. Open the pull request and describe what it changes and why

`build (windows-latest)` and `project rules` must pass, and one approving review is required.

## Releases

```sh
python scripts/release.py bump patch
```

This raises the version and closes the `[Unreleased]` section. Once the change reaches `master`, the release workflow runs the tests, builds the executables and publishes the release. Commits that do not change the version do not make a release.

The rules in `.github/rulesets` are applied with `python scripts/apply_rulesets.py`.
