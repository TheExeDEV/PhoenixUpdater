# PhoenixUpdater

A single executable that installs, updates, verifies and starts Discord Phoenix on Windows, macOS and Linux.

> [!WARNING]
> PhoenixUpdater removes the client-side Phoenix access check and the build expiry timer, so the result is a modified client. Modified clients are against the Discord terms of service and can put your account at risk. This project is not affiliated with Discord.

## Install

Put the program in a folder of its own. Discord Phoenix is installed into a `DiscordPhoenix` folder next to it.

### Windows x64

Download `PhoenixUpdater.exe` from the [latest release](https://github.com/TheExeDEV/PhoenixUpdater/releases/latest) and start it.

### Linux x64

```sh
mkdir -p ~/PhoenixUpdater && cd ~/PhoenixUpdater
curl -fL https://github.com/TheExeDEV/PhoenixUpdater/releases/latest/download/PhoenixUpdater-linux-x64.tar.gz | tar -xz
./PhoenixUpdater
```

### macOS 13 or newer, Apple Silicon and Intel

```sh
mkdir -p ~/PhoenixUpdater && cd ~/PhoenixUpdater
curl -fL https://github.com/TheExeDEV/PhoenixUpdater/releases/latest/download/PhoenixUpdater-macos.tar.gz | tar -xz
./PhoenixUpdater
```

Start PhoenixUpdater every time you want to open Discord Phoenix. It updates the app first when there is a new version.

Every release is built by GitHub Actions from this repository. To confirm where a downloaded file came from, pass its name:

```sh
gh attestation verify PhoenixUpdater.exe --repo TheExeDEV/PhoenixUpdater
```

## Commands

| Command | Action |
| ------- | ------ |
| `start` | Update if needed, verify the files and start the app (default) |
| `update` | Install or update only |
| `check` | Show the installed and latest versions |
| `verify` | Check that the installed files have not been changed |
| `help` | Show the built-in help |

| Option | Meaning |
| ------ | ------- |
| `--directory FOLDER` | Where Discord Phoenix is installed |
| `--package full.distro` | Use an already downloaded Discord package |

The `HTTPS_PROXY` variable is respected on every system, and the system proxy settings on Windows.

## How it works

1. Reads the version manifest from `updates.discord.com`.
2. Downloads the package from `development.dl2.discordapp.net` over HTTPS. Redirects and other addresses are rejected.
3. Checks the SHA-256 of the package before unpacking it.
4. Checks the digital signatures. Windows accepts only Discord and Microsoft, macOS only Discord. Discord does not sign its Linux files, so there the SHA-256 is the only check.
5. Replaces the first instructions of the functions that read the Phoenix access experiment. An unfamiliar build is refused.
6. Turns off the timer that makes a build expire after 14 days, using the switch Discord has for it. If the timer is not found, the app is installed with the timer on and a message says so.
7. Compares the result with the original files.
8. On macOS, signs the changed app locally, because Apple Silicon does not start changed programs otherwise.
9. Swaps the versions. The previous version stays in `DiscordPhoenix.previous`.

It does not read Discord accounts or tokens, change the registry, request administrator rights or send any data of its own.

## Limitations

- The Discord signature of the main program is no longer valid after patching.
- On macOS the changed app loses access to the Discord keychain items, so you may have to sign in again. Camera, microphone and screen recording permissions are asked again after an update.
- Discord has its own integrity checks, and its crash reports can show that the client was changed. PhoenixUpdater does not touch them.
- There is no ARM build for Linux, because Discord does not update its own.
- A build with the timer off does not expire on its own, but Discord can still stop supporting old versions on its servers. Keep starting the app through PhoenixUpdater to get updates.
- If Discord moves the access check to the server, the patch stops working.

## Build

Install [Rust](https://rustup.rs) and Python 3, on Linux also `musl-tools`, then run:

```sh
cargo test
python scripts/build.py
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the project rules and [CHANGELOG.md](CHANGELOG.md) for the changes.

## License

[MIT](LICENSE)
