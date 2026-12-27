# Changelog

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [Unreleased]

## [0.0.3] - 2026-12-27

### Added

- Discord Phoenix no longer shows "This build expires in 7 days" and does not expire 14 days after the build date

### Changed

- An installation made by an older PhoenixUpdater is downloaded and patched again once, even when the Discord version is the same

## [0.0.2] - 2026-12-25

### Added

- Linux x64 build, a single static executable
- macOS build for Apple Silicon and Intel in one executable
- `SHA256SUMS.txt` with the checksums of every release file

## [0.0.1] - 2026-12-24

### Added

- Install, update, verify and start Discord Phoenix with a single executable
- Downloads only from Discord servers, with SHA-256 and digital signature checks
- Removal of the Phoenix access check, with unfamiliar builds refused
- Comparison of the installed files with the original package before every start
- Support for the Windows proxy settings
