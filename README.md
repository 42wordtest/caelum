# Caelum

Caelum is a desktop app for working with coding agents on Apple Silicon Macs
and Linux. Open a folder, ask an agent about the code, and review its changes
alongside the conversation. You can keep separate chats for different projects
and Git worktrees.

## Get started

### 1. Install the desktop app

Choose the installer for your computer from the [latest release](https://github.com/caelurium/caelum/releases/latest).
The separate `caelum-cli` archive is optional.

| Computer | Filename ends in | Install |
| --- | --- | --- |
| Apple Silicon Mac (macOS 13+) | `aarch64.dmg` | Open the disk image, drag **Caelum.app** into **Applications**, then launch it from there. |
| Linux (Intel or AMD) | `x86_64.AppImage` | Follow the [Linux installation steps](docs/linux.md#install-and-update). |
| Linux (ARM64) | `aarch64.AppImage` | Follow the [Linux installation steps](docs/linux.md#install-and-update). |

The macOS app is ad-hoc signed and not notarized. If macOS blocks the first
launch, see [Apple’s instructions for opening an app you trust](https://support.apple.com/en-us/102445).

### 2. Set up a local agent

Caelum uses tools installed on your computer. You only need one:

- [Codex](docs/codex.md#setup) — install the Codex CLI, then run `codex login` in a terminal.
- [OpenCode](docs/opencode.md#setup) — install the OpenCode **v2 CLI**, run `opencode`, then enter `/connect` in OpenCode to connect a model provider.
- **Antigravity** — if you already use the Antigravity CLI, make sure `agy` is on your `PATH`.

If your agent already works in a terminal, try it in Caelum. You don’t need
the Caelum CLI, Rust, or GitHub CLI to start a local chat.

### 3. Ask about a project

1. On **Home**, press **⌘O** on macOS or **Ctrl+O** on Linux. Choose a folder containing code.
2. Check that the folder name appears above the message field. In the toolbar, choose your agent if you have more than one installed.
3. Try asking “Where does this project start, and how do I run its tests? Don’t change any files.” Press **Enter**.

The conversation appears in the sidebar. If you don’t get a reply, see
[first-session troubleshooting](docs/desktop.md#first-session-troubleshooting).

For updates, open [Settings → About](docs/updates.md). To build Caelum from
source, see [Development](docs/development.md).

## Documentation

- [Desktop guide](docs/desktop.md) — sessions, commands, files, worktrees, settings and shortcuts
- [Remote machines](docs/remote-machines.md) — run Codex or OpenCode on Boat or on an SSH machine you control
- [Pull requests](docs/pull-requests.md) — discovery, review feedback, checks and merging
- [CLI guide](docs/cli.md) — terminal sessions and opening desktop projects
- [Codex setup](docs/codex.md) · [OpenCode setup](docs/opencode.md)
- [Architecture](docs/architecture.md) · [Security](docs/security.md)
- [Development](docs/development.md) · [Contributing](docs/contributing.md)
- [Releasing](docs/releasing.md) · [Roadmap](docs/roadmap.md)
- [Workspace design](docs/design/README.md) — native surfaces, previews and interaction fixtures

## Repository

```text
apps/desktop/          Native Rune desktop application
apps/cli/              Standalone CLI
crates/caelum-core/    Shared application logic and provider adapters
crates/caelum-protocol/ Serializable interface types
docs/                 User and developer documentation
```

[MIT License](LICENSE).
