# PhoenixUpdater

A single Windows x64 executable that installs, updates, verifies and starts Discord Phoenix.

> [!WARNING]
> PhoenixUpdater removes the client-side Phoenix access check, so the result is a modified client. Modified clients are against the Discord terms of service and can put your account at risk. This project is not affiliated with Discord.

## Install

1. Download `PhoenixUpdater.exe` from the [latest release](https://github.com/TheExeDEV/PhoenixUpdater/releases/latest).
2. Put it in a folder of its own.
3. Start it. Discord Phoenix is installed into a `DiscordPhoenix` folder next to it.

Start `PhoenixUpdater.exe` every time you want to open Discord Phoenix. It updates the app first when there is a new version.

Every release is built by GitHub Actions from this repository. To confirm where a downloaded file came from:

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

The Windows proxy settings and the `HTTPS_PROXY` variable are respected.

## How it works

1. Reads the version manifest from `updates.discord.com`.
2. Downloads the package from `development.dl2.discordapp.net` over HTTPS. Redirects and other addresses are rejected.
3. Checks the SHA-256 of the package before unpacking it.
4. Checks the digital signature of every executable and library. Only Discord and Microsoft are accepted.
5. Replaces the first 3 bytes of each function that checks Phoenix access. An unfamiliar build is refused.
6. Compares the result with the original files and swaps the versions. The previous version stays in `DiscordPhoenix.previous`.

It does not read Discord accounts or tokens, change the registry, request administrator rights or send any data of its own.

## Limitations

- The signature of `DiscordDevelopment.exe` is no longer valid after patching.
- If Discord moves the access check to the server, the patch stops working.

## Build

Install [Rust](https://rustup.rs), then run:

```sh
cargo build --release
cargo test
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the project rules and [CHANGELOG.md](CHANGELOG.md) for the changes.

## License

[MIT](LICENSE)
