<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

**English** · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · [Español](README.es.md) · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay is a NAS monitoring and management tool written in Rust. Its native macOS client uses GPUI to show CPU and memory usage, disk activity, network traffic, and Docker container status in real time. The agent runs on Linux or macOS and is read-only by default. Try the offline demo without a cloud account or a running agent.

## Getting Started

### 1. Build & Explore Offline Demo

If you already have the Mac app bundle, double-click **RBay.app**. To build from source on a Mac with Xcode and Rust stable installed:

```sh
./scripts/build.sh
open dist/RBay.app
```

On launch, RBay opens with the simulated virtual host **Atlas**. Metrics are generated locally—demo mode makes no remote requests and mounts no shares, and reopening the app returns to demo mode. Local builds target the host Mac architecture and use ad-hoc signing (not Apple-notarized).

### 2. Try Real Local Metrics on Mac

From the repository root, run:

```sh
./scripts/try-local.sh
```

This script builds the client and agent if needed, generates a one-time token, starts a temporary local agent, and connects RBay to it. Closing the window stops the temporary agent; no background service is installed. If the default port is busy, run `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Connect to Your Linux NAS

1. Make sure your host can run a standalone Linux binary and is reachable over SSH. Plain SMB shares or vendor web panels do not directly expose RBay metrics. Use the matching-architecture `rbay-agent` binary, or build it from the repository root:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Generate a random access token (24–1024 non-whitespace ASCII characters, e.g., 48 alphanumeric characters from a password manager). Enter it silently in Bash and start the agent:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   When using a prebuilt Linux archive, extract it and replace the last line with `./rbay-agent`. By default, `rbay-agent` binds only to `127.0.0.1` on port `8791`.
3. Open a new terminal on your Mac, replace the username and host, and keep the SSH tunnel open:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. In RBay, click **Connect Device → Add Device**, keep `RBay Agent` mode and `http://127.0.0.1:8791`, enter the token, and click **Verify & Connect**. Use a distinct local port for each additional host, or connect through your own HTTPS reverse proxy.

## Views & Keyboard Shortcuts

| Shortcut | View | What It Shows |
| --- | --- | --- |
| ⌘1 | Overview | CPU, memory, temperatures, and disk I/O; click cards for per-core load and 5m / 15m / 1h history |
| ⌘2 | Storage | System and mounted volume usage; Compatible Portal can also report storage pools and datasets |
| ⌘3 | Network | Live speed plus hourly, daily, and monthly totals (tracked in UTC by the agent without WAN/LAN split) |
| ⌘4 | Docker Containers | Filter by container state and expand to inspect or copy image names |
| ⌘5 | Shared Files | Hand off user-configured SMB share paths to Finder (Finder handles SMB credentials and operations) |
| ⌘6 | Services | Open custom HTTPS shortcuts and same-origin HTTPS service directory links in your browser |
| ⌘7 | Devices & Connections | Add, switch, edit, remove, or reconnect hosts, or return to demo mode anytime |

Additional shortcuts: `⌘R` refreshes manually, `⇧⌘P` pauses or resumes auto-refresh, and `⌘W` closes/quits.

Missing sensors display `—`. History and traffic counters live in agent memory and reset when the agent restarts. Live metrics refresh roughly every 2 seconds, while storage capacity may lag by up to a minute. Volumes may share the same underlying disk—do not sum displayed sizes directly.

### Docker Access

By default, `rbay-agent` does not read Docker. To enable container monitoring on the host, explicitly set `RBAY_DOCKER=1` when starting the agent. The agent never escalates privileges on your behalf.

**Web console, files and storage:** Start the agent with `RBAY_WEB=1`. Open `http://127.0.0.1:8791/console/` locally or through the SSH tunnel and enter the same token. File access is off by default. Set `RBAY_FILES_ROOT` to the absolute path of an existing dedicated directory for read-only browsing and downloads. Add `RBAY_FILES_WRITE=1` only if every administrator token holder may upload, create folders, rename, move items to trash, restore them and change the capacity warning and free-space reserve. Docker permissions are separate.

**Optional container management:** Check the Docker context and `DOCKER_HOST` first. Start the agent with both `RBAY_DOCKER=1` and `RBAY_MANAGE=containers`. **Anyone with the administrator token can then start, stop, or restart any manageable container in the list.** Expand a row to act. The client asks for confirmation before stopping or restarting a service. The agent refuses to stop or restart containers started with `--rm` because Docker would delete them. Remove `RBAY_MANAGE` and restart the agent to restore read-only Docker access. Demo and portal modes remain read-only.

## Multiple pools and RBay OS

With `RBAY_WEB=1`, set `RBAY_SITE` instead of `RBAY_FILES_ROOT` to a private directory containing `pools.json`. Each pool uses an existing directory or mount point. On Mac, open **Members** or **Network shares** from **Shared Files**. Members sign in to the web console with individual tokens and can access files only as permitted for each pool. SMB/NFS rules generate drafts that you must review and apply manually on the server.

Run `RBay Console.command` on Mac to try `Team` (read/write) and `Archive` (read-only). For bootable Debian 13 virtual disk images for ARM64 and amd64, see `os/IMAGE.md`. Installation, upgrades, rollback and recovery are covered in `os/INSTALL.md`.

For a physical machine, use the AMD64 (BIOS/UEFI) or ARM64 (UEFI) installer ISO. Back up your data first and confirm the target disk manually. [ISO · 简体中文](../os/iso/README.md)

## Interface Language

You can switch the interface language at any time from the sidebar language selector or the **Language** menu, with **System Default** plus 13 locale options saved locally on your Mac. To override the language for a single launch, pass `--lang` on the command line (for example, `--lang ja`).

## Authentication, Privacy & Data Handling

- **Local settings only:** RBay stores only device name, endpoint URL, connection mode, SMB share paths, and service shortcut links in `~/Library/Application Support/RBay/servers.json`. Never place secrets in those fields. Removing a device affects only the Mac configuration.
- **Session-only tokens:** Access tokens are kept only in process memory for the current session and are never written to disk; re-enter the token after restarting RBay.
- **Transport safety:** Non-loopback endpoints require HTTPS, and the client never follows HTTP redirects. Format SMB shares as `smb://nas.local/Shared` and service shortcuts as `https://photos.example.org` (comma-separated when adding multiple), omitting credentials, query parameters, and fragments.
- **Compatible Portal mode:** Intended only for HTTPS services implementing the same read-only JSON schema behind your own network or reverse-proxy access control. Portal mode sends no token, reports Internet and LAN traffic separately, and uses portal time labels. See the [Agent Guide](../agent/README.md) and [Data Model](../src/model.rs) for endpoints and schemas.
- **Troubleshooting:** On timeouts, check the SSH tunnel or proxy. On stale sample warnings, check the agent and system clocks on both machines. If only offline demo data appears, add or select a device rather than treating simulated values as real diagnostics.

## Development & Verification

The Mac client and the agent maintain separate locked dependencies. On Linux, you only need to build and test inside `agent/` with no GUI libraries required. On Mac, run from the repository root:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

The first `--probe` checks offline demo mode; the second starts a real local agent. To probe an existing agent, export `RBAY_TOKEN` and pass `--probe --url http://127.0.0.1:8791`. Exit code is `1` on probe failure and `2` on invalid arguments.

### Local Packaging

From a clean Git checkout with Python 3.11+, run `python3 scripts/package.py`. It exports a source archive from the current commit without Git history, packages the Mac app and local agent if built, and packages Linux archives if `dist/rbay-agent-linux-{x86_64,aarch64}` cross-builds exist. Rebuild all binaries from the same commit beforehand to avoid stale artifacts. The script uploads nothing.

RBay source code is licensed under the [MIT License](../LICENSE); third-party dependencies retain their own licenses.
