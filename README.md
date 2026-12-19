<div align="center">

# gander

**A cross-platform interactive process viewer written in Rust.**<br>
Like `htop`, with a live process inspector that stays on screen while you browse.

<p>
  <a href="https://github.com/pandasir/gander/actions/workflows/ci.yml"><img src="https://github.com/pandasir/gander/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/v/release/pandasir/gander?style=flat-square&label=release" alt="Release" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/downloads/pandasir/gander/total?style=flat-square&label=downloads" alt="Downloads" /></a>
  <a href="https://crates.io/crates/gander-bin"><img src="https://img.shields.io/crates/v/gander-bin?style=flat-square&label=crates.io" alt="crates.io" /></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.89%2B-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" /></a>
  <a href="#platform-support"><img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20FreeBSD-informational?style=flat-square" alt="Platforms" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--2.0--or--later-blue?style=flat-square" alt="License: GPL-2.0-or-later" /></a>
</p>

<p>
  <b>English</b> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

<p>
  <a href="#features">Features</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#views-and-keybindings">Keybindings</a> ·
  <a href="#configuration">Configuration</a> ·
  <a href="#documentation">Docs</a>
</p>

<p>
  <a href="https://pandasir.github.io/gander/">Website</a> ·
  <a href="https://pandasir.github.io/gander/vs-htop.html">vs htop</a> ·
  <a href="https://pandasir.github.io/gander/vs-btop.html">vs btop</a> ·
  <a href="https://pandasir.github.io/gander/vs-bottom.html">vs bottom</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-macos.html">macOS</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-freebsd.html">FreeBSD</a> ·
  <a href="https://pandasir.github.io/gander/json-process-list.html">JSON mode</a>
</p>

<br>

<img src="assets/demo.gif" alt="gander demo: selecting a process with the live inspector, switching to tree view, and pressing L for the classic htop layout" width="900" />

</div>

---

**gander** shows what is running on your machine and how much it costs, on Linux, macOS, and FreeBSD. It keeps most of `htop`'s keybindings and imports an existing `htoprc`, so there is little to relearn — while adding a three-column `panels` layout with a live inspector and a scriptable `--json` batch mode.

Built with [ratatui](https://ratatui.rs) and [crossterm](https://github.com/crossterm-rs/crossterm). No `ncurses` development headers required.

## Features

- **Live process inspector (`panels` layout)** — Compact system column on the left, process table in the middle, and a detail inspector on the right that tracks the selected process (command line, state, CPU, memory, and runtime) without leaving the list.
- **Classic `htop` layout on demand (`L`)** — Switch between `panels` and the full-width `htop` layout at any time; your choice is persisted. Per-core headers use htop's ladder (1/2/4/8 cores per line), so a 128-core host uses 9 header rows instead of 65.
- **Familiar `htop` ergonomics** — Retains standard navigation, tree, sort, signal, and filter bindings. Import an existing configuration with `--import-htoprc`.
- **Background sampling** — Sampling runs off the render thread against immutable snapshots, so UI input stays responsive while metrics refresh.
- **Scriptable batch mode** — `--json`, `-n`, `--sort`, `--filter`, `--limit`, and `--threads` run without a TUI. Unavailable metrics are emitted as `null` with explicit reasons in `availability` rather than fabricated zeros.
- **Native platform backends** — Reads `/proc` on Linux, `sysctl`/Mach/`libproc` on macOS, and `sysctl`/`libkvm` on FreeBSD.
- **Deep Linux telemetry** — Optional columns and meters for PSS/EPSS, PSI, zram/zswap, GPU usage (`drm-usage-stats`), TASKSTATS delay accounting, and container identity.
- **Tabs & themes** — Fresh configs include `CPU`, `Memory`, and `All` tabs with independent columns and sorting, plus 8 built-in color schemes (including a light theme, `paper`).

## Views and Keybindings

| `panels` (default) | `htop` (`L`) | Tree view (`t`) |
|:---:|:---:|:---:|
| ![panels layout](assets/screenshot-panels.png) | ![htop layout](assets/screenshot-htop.png) | ![tree view](assets/screenshot-tree.png) |

<details open>
<summary><b>Essential keys</b></summary>

| Key | Action |
|---|---|
| `F1` / `h` / `?` | Help |
| `F2` | Setup (Header, Columns, Tabs, Display, Colors) |
| `F3` / `/` | Incremental search |
| `F4` / `\` | Incremental filter (stays visible with match counts) |
| `F5` / `t` | Toggle tree view (`*` collapses/expands the whole tree) |
| `F6` | Sort picker (`<` / `>` cycle fields, `I` reverses direction) |
| `u` | Searchable owner picker |
| `w` | Full-width, resize-aware command line view |
| `F9` / `k` | Send signal (to tagged processes, or selection) |
| `F10` / `q` | Quit and save config (`Ctrl-C` exits immediately with status 130 without saving) |

</details>

| Key | Behavior in gander (differs from `htop`) |
|---|---|
| `L` | Switch between `panels` and `htop` layouts |
| `B` / `V` | Toggle the system sidebar / inspector in `panels` layout |
| `m` | Cycle the selected header meter's display mode |
| `[` / `]` | Slower / faster sampling (`+` / `-` fold/expand subtrees in tree view) |
| `Shift+Left` / `Shift+Right` | Move the header meter cursor |

See [docs/KEYS.md](docs/KEYS.md) for the complete keymap (including info panels for affinity, I/O priority, env, open files, locks, and security context) and [docs/LAYOUT.md](docs/LAYOUT.md) for terminal degradation rules.

## How It Compares

| Feature | gander | htop | btop | bottom |
|---|:---:|:---:|:---:|:---:|
| Terminal UI | Yes | Yes | Yes | Yes |
| Linux / macOS / FreeBSD | Yes | Yes | Partial | Yes |
| Keeps `htop`'s keybindings | Yes | — | No | No |
| Imports an existing `htoprc` | Yes | — | No | No |
| Selected process inspector alongside list | Yes | No | No | No |
| Alternative non-`htop` layout | `panels` | — | Yes | Yes |
| `--json` batch mode | Yes | No | No | No |

The practical difference is in the last two rows: instead of forcing you to open a separate screen to inspect one process, `gander` keeps the inspector beside the table while letting you jump back to `htop`'s layout with `L`.

## Platform Support

| Capability | Linux | macOS | FreeBSD |
|---|:---:|:---:|:---:|
| Process, CPU, and memory view | Yes | Yes | Yes |
| Host network throughput | Yes | Yes | Yes |
| Host disk throughput (`DiskIO`) | Yes | — | Yes |
| Container columns | Yes | — | — |
| PSS / GPU / delay accounting columns | Yes | — | — |
| CPU affinity editing | Yes | Hint only | Yes |

Other Unix targets may compile, but have no live backend. There is no Windows backend. See [docs/PORTABILITY.md](docs/PORTABILITY.md) for backend limits and implementation notes.

## Installation

### Quick Install

| Platform / Method | Command |
|---|---|
| **Homebrew** (macOS) | `brew install pandasir/tap/gander` |
| **Debian / Ubuntu** | `sudo apt install gander` *(see repo setup below)* |
| **Fedora / RHEL / Rocky / Alma** | `sudo dnf install gander` *(see repo setup below)* |
| **crates.io** (Rust 1.89+) | `cargo install gander-bin` |
| **Arch Linux** (from source) | `git clone https://github.com/pandasir/gander && cd gander/packaging/aur && makepkg -si` |

> [!NOTE]
> The crates.io package is named `gander-bin` because `gander` is already taken by an unrelated, yanked crate. The installed binary is still `gander`.

<details>
<summary><b>Debian / Ubuntu (APT) and Fedora / RHEL (DNF) signed repositories</b></summary>

Both repositories are GPG-signed and verified by the client (`InRelease` for `apt`; `gpgcheck=1` and `repo_gpgcheck=1` for `dnf`).

```bash
# Debian, Ubuntu, Linux Mint, …
sudo mkdir -p /usr/share/keyrings
curl -fsSL https://pandasir.github.io/gander/gander.gpg \
  | sudo gpg --dearmor -o /usr/share/keyrings/gander.gpg
echo "deb [signed-by=/usr/share/keyrings/gander.gpg] https://pandasir.github.io/gander stable main" \
  | sudo tee /etc/apt/sources.list.d/gander.list
sudo apt update && sudo apt install gander

# Fedora, RHEL, Rocky, Alma, openSUSE, …
sudo rpm --import https://pandasir.github.io/gander/RPM-GPG-KEY-gander
sudo curl -fsSL https://pandasir.github.io/gander/gander.repo \
  -o /etc/yum.repos.d/gander.repo
sudo dnf install gander
```

To install a single `.deb` or `.rpm` file from [GitHub Releases](https://github.com/pandasir/gander/releases) without adding a repository:

```bash
sudo apt install ./gander_<version>-1_amd64.deb      # or arm64
sudo dnf install ./gander-<version>-1.x86_64.rpm     # or aarch64
```

Every package is covered by `SHA256SUMS`.

</details>

<details>
<summary><b>Prebuilt binaries (tar.gz + SHA-256)</b></summary>

Download the archive for your target from [GitHub Releases](https://github.com/pandasir/gander/releases). Each archive includes a `.sha256` checksum file.

| Platform | Target |
|---|---|
| macOS (Apple Silicon) | `aarch64-apple-darwin` |
| macOS (Intel) | `x86_64-apple-darwin` |
| Linux (x86_64, glibc) | `x86_64-unknown-linux-gnu` |
| Linux (x86_64, static musl) | `x86_64-unknown-linux-musl` |
| Linux (arm64, glibc) | `aarch64-unknown-linux-gnu` |
| Linux (arm64, static musl) | `aarch64-unknown-linux-musl` |
| FreeBSD (x86_64) | `x86_64-unknown-freebsd` |

```bash
tar -xzf gander-<version>-<target>.tar.gz
mkdir -p ~/.local/bin
install -m755 gander-<version>-<target>/gander ~/.local/bin/gander
```

The `musl` builds are statically linked and do not depend on the host's glibc.

</details>

<details>
<summary><b>Arch Linux note</b></summary>

There is currently no published AUR package. AUR account registration has been closed since the [malicious-packages incident](https://archlinux.org/news/active-aur-malicious-packages-incident/) in June 2026, and Arch's DevOps team has stated there is no manual account-creation process. The `PKGBUILD` in `packaging/aur/` is the same file that would be published, so running `makepkg -si` builds the identically packaged binary from source.

</details>

<details>
<summary><b>Build from source</b></summary>

Requires **Rust 1.89+**. No `ncurses` or `libcurses` development headers are needed.

```bash
git clone https://github.com/pandasir/gander
cd gander
cargo install --locked --path crates/bin
```

Or run without installing:

```bash
cargo run --release -p gander-bin
```

</details>

## Quick Start

Try it in 60 seconds: install, run `gander`, move through processes with the arrow keys, press `L` to toggle the classic `htop` layout, and press `q` to quit.

### Interactive TUI

```bash
gander                                                # launch in panels layout
gander --delay 500                                    # sample every 500 ms
gander --import-htoprc ~/.config/htop/htoprc --save   # migrate from htop
```

### Batch Mode & Scripting

```bash
gander -n 5 -d 1000                        # five text samples, one per second
gander --json --limit 10                   # one JSON snapshot (top 10 rows)
gander -n 1 --sort PERCENT_MEM --limit 20  # top 20 processes by memory
gander -F "python|node"                    # case-insensitive fixed-string filter
gander --json --threads --limit 20         # include one row per thread
gander --json -n 2 -d 1000 | jq -s '.'     # collect repeated JSON snapshots
```

> [!TIP]
> Filter terms (`-F` / `--filter`) are **case-insensitive fixed strings** separated by `|`, not regular expressions. Run `gander --help` for the full option list.

Batch mode takes one unreported warm-up interval before its first output (`-n` counts emitted snapshots only). Basic resource metrics are nullable in JSON and accompanied by an `availability` status map (`available`, `warming_up`, `permission_denied`, `unsupported`, or `read_error`), while text and TUI views display `-` for unavailable values. Genuine zero remains numeric:

```json
{
  "pid": 123,
  "rss": null,
  "mem_percent": null,
  "availability": {
    "rss": "permission_denied",
    "mem_percent": "permission_denied"
  }
}
```

See [docs/METRICS.md](docs/METRICS.md) and [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) for the full data contract.

## Configuration

| Item | Path / Details |
|---|---|
| Config file | `$GANDER_CONFIG`, else `$XDG_CONFIG_HOME/gander/config.toml` (`~/.config/gander/config.toml`) |
| Search / filter history | `$XDG_STATE_HOME/gander/` (`~/.local/state/gander/`) |
| Save behavior | Saved atomically on clean exit only; invalid files error out without being overwritten |
| Starter tabs | `CPU`, `Memory`, and `All` on fresh installs (existing/imported tabs are preserved) |
| Core grid cap | `system_cores_max` (`0` = auto-fit; truncated grids show e.g. `64/128 cores`). Also in `F2` → Display |
| Color themes (`color_scheme`) | `gander`, `default`, `monochrome`, `midnight`, `classic`, `verdant`, `paper` *(light)*, `quiet` |

## Linux-Specific Telemetry

Enable any of these via `F2` → Columns or `F2` → Header. Unmeasured values render as `-`, never `0`.

| Metric / Meter | Source | Notes |
|---|---|---|
| `M_PSS`, `M_EPSS`, `M_PRIVATE`, `M_SWAP` | `smaps_rollup` | Read on demand |
| `GPU%`, `GPU_TIME` | `drm-usage-stats` | No vendor SDK required |
| `CPUD%`, `IOD%`, `SWPD%` | TASKSTATS delay accounting | Requires `CAP_NET_ADMIN` |
| `CONTAINER`, `CGROUP` | cgroup path + PID namespace | Container identity |
| `PSI`, `Zram`, `Zswap`, `HugePages` | `/proc` & sysfs | Optional header meters |

See [docs/DESIGN.md](docs/DESIGN.md) and [docs/PORTABILITY.md](docs/PORTABILITY.md) for implementation details.

## FAQ

<details>
<summary><b>Is gander a drop-in replacement for htop?</b></summary>

Yes and no. It reads the same system data, keeps `htop`'s keybindings, and can import your `htoprc`. The default layout (`panels`) is intentionally different so you can inspect the selected process beside the table, and `L` switches back to the classic full-width layout whenever you want it.

</details>

<details>
<summary><b>Does it work on Windows?</b></summary>

No. The three live backends are `/proc` (Linux), `sysctl`/Mach/`libproc` (macOS), and `sysctl`/`libkvm` (FreeBSD).

</details>

<details>
<summary><b>Why is the crates.io package called <code>gander-bin</code>?</b></summary>

Because the `gander` name on crates.io is already taken by an unrelated, long-yanked crate. The installed command is still `gander`.

</details>

<details>
<summary><b>Why doesn't it depend on ncurses?</b></summary>

It renders with [ratatui](https://ratatui.rs) and [crossterm](https://github.com/crossterm-rs/crossterm), so you don't need `ncurses` development headers to build or run it.

</details>

<details>
<summary><b>Can I use it in scripts or monitoring pipelines?</b></summary>

Yes. `--json`, `-n`, `--sort`, `--filter`, `--limit`, and `--threads` all work without launching the TUI.

</details>

## Development

The workspace is organized into four crates:

| Crate | Responsibility |
|---|---|
| `gander-core` | Platform sampling, parsing, process model, and actions |
| `gander-config` | TOML settings, history persistence, and `htoprc` import |
| `gander-tui` | Rendering, layouts, input handling, and runtime |
| `gander-bin` | CLI argument parsing, batch output, and executable |

```bash
cargo build --locked
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo bench -p gander-core
```

> [!NOTE]
> Live macOS tests read the system process table and may need to run outside a restricted sandbox.

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full development and review workflow.

## Documentation

| Document | Contents |
|---|---|
| [docs/KEYS.md](docs/KEYS.md) | Complete keymap, info panels, and batch mode |
| [docs/LAYOUT.md](docs/LAYOUT.md) | `panels` layout and narrow-terminal degradation |
| [docs/METRICS.md](docs/METRICS.md) | Metric availability statuses, CPU units, and JSON contract |
| [docs/PORTABILITY.md](docs/PORTABILITY.md) | Backend matrix and platform limitations |
| [docs/DESIGN.md](docs/DESIGN.md) | Architecture and data model |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | Repeatable PTY benchmark protocol |
| [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) | Unreleased migration notes |
| [docs/SIGNING.md](docs/SIGNING.md) | Repository signing key and rotation |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Completed milestones and future work |
| [assets/README.md](assets/README.md) | Screenshots, demo tapes, and regeneration steps |
| [CHANGELOG.md](CHANGELOG.md) | Release history |

## Contributing & Security

Bug reports, platform observations, and focused pull requests are welcome — start with [CONTRIBUTING.md](CONTRIBUTING.md).

Please report security vulnerabilities privately following [SECURITY.md](SECURITY.md) rather than opening a public issue.

## License

Licensed under [GPL-2.0-or-later](LICENSE). `gander` draws its behavior, keybindings, and column semantics from `htop`; derivatives must keep a compatible license and credit it.

---

<div align="center">
  <sub>Built with <a href="https://ratatui.rs">ratatui</a> and <a href="https://github.com/crossterm-rs/crossterm">crossterm</a> · <a href="#gander">Back to top ↑</a></sub>
</div>
