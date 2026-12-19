<div align="center">

# gander

**用 Rust 编写的跨平台交互式进程查看器。**<br>
像 `htop` 一样熟悉，同时让选中进程的实时详情面板始终留在屏幕上。

<p>
  <a href="https://github.com/pandasir/gander/actions/workflows/ci.yml"><img src="https://github.com/pandasir/gander/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/v/release/pandasir/gander?style=flat-square&label=release" alt="Release" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/downloads/pandasir/gander/total?style=flat-square&label=downloads" alt="Downloads" /></a>
  <a href="https://crates.io/crates/gander-bin"><img src="https://img.shields.io/crates/v/gander-bin?style=flat-square&label=crates.io" alt="crates.io" /></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.89%2B-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" /></a>
  <a href="#平台支持"><img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20FreeBSD-informational?style=flat-square" alt="Platforms" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--2.0--or--later-blue?style=flat-square" alt="License: GPL-2.0-or-later" /></a>
</p>

<p>
  <a href="README.md">English</a> ·
  <b>简体中文</b> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a>
</p>

<p>
  <a href="#特性">特性</a> ·
  <a href="#安装">安装</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#界面与按键">按键</a> ·
  <a href="#配置">配置</a> ·
  <a href="#文档">文档</a>
</p>

<p>
  <a href="https://pandasir.github.io/gander/">官网</a> ·
  <a href="https://pandasir.github.io/gander/vs-htop.html">vs htop</a> ·
  <a href="https://pandasir.github.io/gander/vs-btop.html">vs btop</a> ·
  <a href="https://pandasir.github.io/gander/vs-bottom.html">vs bottom</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-macos.html">macOS</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-freebsd.html">FreeBSD</a> ·
  <a href="https://pandasir.github.io/gander/json-process-list.html">JSON 模式</a>
</p>

<br>

<img src="assets/demo.gif" alt="gander 演示：选中进程查看实时详情、切换树状视图、按 L 切换到经典 htop 布局" width="900" />

</div>

---

**gander** 在 Linux、macOS 和 FreeBSD 上实时展示系统进程及其资源消耗。它沿用大部分 `htop` 按键并支持直接导入现有 `htoprc`，几乎无需重新适应；同时提供三栏 `panels` 布局与实时详情面板，并内置面向脚本的 `--json` 批处理模式。

基于 [ratatui](https://ratatui.rs) 与 [crossterm](https://github.com/crossterm-rs/crossterm) 构建，无需安装 `ncurses` 开发头文件。

## 特性

- **实时详情面板（`panels` 布局）** — 左侧紧凑系统栏，中间进程表，右侧详情面板实时跟随当前选中进程，无需离开列表即可查看命令行、状态、CPU、内存和运行时间。
- **随时切回经典 `htop` 布局（`L`）** — 在 `panels` 和全宽 `htop` 布局间一键切换并记住偏好。每核心表头遵循 htop 的排列阶梯（1/2/4/8 核/行），128 核机器只占 9 行表头，而不是 65 行。
- **熟悉的 `htop` 操作体验** — 沿用导航、树状视图、排序、信号与过滤按键，并支持通过 `--import-htoprc` 导入已有配置。
- **后台采样** — 采样与渲染解耦，渲染端读取不可变快照，刷新数据时交互依然流畅。
- **脚本友好的批处理模式** — `--json`、`-n`、`--sort`、`--filter`、`--limit` 和 `--threads` 无需启动 TUI；无法获取的指标输出 `null` 并在 `availability` 中注明原因，不与真实零值混淆。
- **原生平台后端** — Linux 读取 `/proc`，macOS 使用 `sysctl`/Mach/`libproc`，FreeBSD 使用 `sysctl`/`libkvm`。
- **丰富的 Linux 遥测数据** — 支持 PSS/EPSS、PSI、zram/zswap、GPU 使用率（`drm-usage-stats`）、TASKSTATS 延迟统计和容器识别等可选列与 meter。
- **多标签页与主题** — 首次启动自带 `CPU`、`Memory`、`All` 标签页（各自独立配置列与排序），内置 8 套配色主题（含浅色主题 `paper`）。

## 界面与按键

| `panels`（默认） | `htop`（`L`） | 树状视图（`t`） |
|:---:|:---:|:---:|
| ![panels 布局](assets/screenshot-panels.png) | ![htop 布局](assets/screenshot-htop.png) | ![树状视图](assets/screenshot-tree.png) |

<details open>
<summary><b>常用按键</b></summary>

| 按键 | 作用 |
|---|---|
| `F1` / `h` / `?` | 帮助 |
| `F2` | 设置（Header、Columns、Tabs、Display、Colors） |
| `F3` / `/` | 增量搜索 |
| `F4` / `\` | 增量过滤（确认后持续显示及匹配计数） |
| `F5` / `t` | 切换树状视图（`*` 折叠/展开整棵树） |
| `F6` | 排序选择器（`<` / `>` 切换字段，`I` 反转方向） |
| `u` | 可搜索的用户选择器 |
| `w` | 全宽、随窗口换行的完整命令行视图 |
| `F9` / `k` | 发送信号（作用于已标记进程或当前选中行） |
| `F10` / `q` | 退出并保存配置（`Ctrl-C` 立即以退出码 130 退出且不保存） |

</details>

| 按键 | gander 中的行为（与 `htop` 不同） |
|---|---|
| `L` | 在 `panels` 与 `htop` 布局间切换 |
| `B` / `V` | 在 `panels` 布局中独立切换系统侧栏 / 详情面板 |
| `m` | 切换当前选中表头 meter 的显示模式 |
| `[` / `]` | 放慢 / 加快采样（树模式下 `+` / `-` 折叠/展开子树） |
| `Shift+Left` / `Shift+Right` | 移动表头 meter 光标 |

完整按键表（包括 CPU 亲和性、I/O 优先级、环境变量、打开文件、文件锁与安全上下文等详情面板）见 [docs/KEYS.md](docs/KEYS.md)；窄终端降级规则见 [docs/LAYOUT.md](docs/LAYOUT.md)。

## 和其他工具比

| 特性 | gander | htop | btop | bottom |
|---|:---:|:---:|:---:|:---:|
| 终端界面 | 有 | 有 | 有 | 有 |
| Linux / macOS / FreeBSD | 全支持 | 全支持 | 部分 | 全支持 |
| 沿用 `htop` 按键 | 是 | — | 否 | 否 |
| 导入现有 `htoprc` | 是 | — | 否 | 否 |
| 选中进程详情常驻列表旁 | 是 | 否 | 否 | 否 |
| 非 `htop` 布局 | `panels` | — | 有 | 有 |
| `--json` 批处理模式 | 有 | 无 | 无 | 无 |

日常使用里最关键的差异在最后两行：`gander` 不需要你切到另一个界面去查看单个进程，详情面板始终就在表格旁；想回到熟悉的 `htop` 布局时，按 `L` 即可。

## 平台支持

| 能力 | Linux | macOS | FreeBSD |
|---|:---:|:---:|:---:|
| 进程、CPU 和内存视图 | 支持 | 支持 | 支持 |
| 主机网络吞吐 | 支持 | 支持 | 支持 |
| 主机磁盘吞吐（`DiskIO`） | 支持 | — | 支持 |
| 容器列 | 支持 | — | — |
| PSS / GPU / 延迟统计列 | 支持 | — | — |
| CPU 亲和性编辑 | 支持 | 仅提示 | 支持 |

其他 Unix 目标可能可以编译，但没有可用的实时后端；暂不支持 Windows。详见 [docs/PORTABILITY.md](docs/PORTABILITY.md)。

## 安装

### 快速安装

| 平台 / 方式 | 命令 |
|---|---|
| **Homebrew**（macOS） | `brew install pandasir/tap/gander` |
| **Debian / Ubuntu** | `sudo apt install gander` *（需先配置下方软件源）* |
| **Fedora / RHEL / Rocky / Alma** | `sudo dnf install gander` *（需先配置下方软件源）* |
| **crates.io**（Rust 1.89+） | `cargo install gander-bin` |
| **Arch Linux**（源码构建） | `git clone https://github.com/pandasir/gander && cd gander/packaging/aur && makepkg -si` |

> [!NOTE]
> crates.io 上的包名为 `gander-bin`，因为 `gander` 已被一个无关且已 yank 的 crate 占用；安装后的命令仍然是 `gander`。

<details>
<summary><b>Debian / Ubuntu（APT）与 Fedora / RHEL（DNF）签名软件源</b></summary>

两个软件源均经过 GPG 签名并由客户端校验（`apt` 校验 `InRelease`；`dnf` 启用 `gpgcheck=1` 与 `repo_gpgcheck=1`）。

```bash
# Debian、Ubuntu、Linux Mint 等
sudo mkdir -p /usr/share/keyrings
curl -fsSL https://pandasir.github.io/gander/gander.gpg \
  | sudo gpg --dearmor -o /usr/share/keyrings/gander.gpg
echo "deb [signed-by=/usr/share/keyrings/gander.gpg] https://pandasir.github.io/gander stable main" \
  | sudo tee /etc/apt/sources.list.d/gander.list
sudo apt update && sudo apt install gander

# Fedora、RHEL、Rocky、Alma、openSUSE 等
sudo rpm --import https://pandasir.github.io/gander/RPM-GPG-KEY-gander
sudo curl -fsSL https://pandasir.github.io/gander/gander.repo \
  -o /etc/yum.repos.d/gander.repo
sudo dnf install gander
```

如果不想添加软件源，也可以直接安装 [GitHub Releases](https://github.com/pandasir/gander/releases) 中的安装包：

```bash
sudo apt install ./gander_<version>-1_amd64.deb      # ARM 机器用 arm64
sudo dnf install ./gander-<version>-1.x86_64.rpm     # ARM 机器用 aarch64
```

旁边的 `SHA256SUMS` 覆盖所有安装包。

</details>

<details>
<summary><b>预编译二进制（tar.gz + SHA-256）</b></summary>

从 [GitHub Releases](https://github.com/pandasir/gander/releases) 下载对应平台的压缩包，每个压缩包都附带 `.sha256` 校验文件。

| 平台 | Target |
|---|---|
| macOS（Apple Silicon） | `aarch64-apple-darwin` |
| macOS（Intel） | `x86_64-apple-darwin` |
| Linux（x86_64，glibc） | `x86_64-unknown-linux-gnu` |
| Linux（x86_64，静态 musl） | `x86_64-unknown-linux-musl` |
| Linux（arm64，glibc） | `aarch64-unknown-linux-gnu` |
| Linux（arm64，静态 musl） | `aarch64-unknown-linux-musl` |
| FreeBSD（x86_64） | `x86_64-unknown-freebsd` |

```bash
tar -xzf gander-<version>-<target>.tar.gz
mkdir -p ~/.local/bin
install -m755 gander-<version>-<target>/gander ~/.local/bin/gander
```

`musl` 版本为静态链接，不依赖宿主机的 glibc。

</details>

<details>
<summary><b>Arch Linux 说明</b></summary>

目前没有已发布的 AUR 包。自 2026 年 6 月的[恶意包事件](https://archlinux.org/news/active-aur-malicious-packages-incident/)之后，AUR 账号注册一直关闭，Arch DevOps 团队也说明目前没有人工开通渠道。`packaging/aur/` 下的 `PKGBUILD` 与拟提交版本完全一致，执行 `makepkg -si` 即可从源码构建相同打包格式的二进制。

</details>

<details>
<summary><b>从源码构建</b></summary>

需要 **Rust 1.89+**，无需 `ncurses` 或 `libcurses` 开发头文件。

```bash
git clone https://github.com/pandasir/gander
cd gander
cargo install --locked --path crates/bin
```

也可以不安装，直接运行：

```bash
cargo run --release -p gander-bin
```

</details>

## 快速开始

60 秒上手：安装后运行 `gander`，用方向键选择进程，按 `L` 切换经典 `htop` 布局，按 `q` 退出。

### 交互式 TUI

```bash
gander                                                # 以 panels 布局启动
gander --delay 500                                    # 每 500 ms 采样一次
gander --import-htoprc ~/.config/htop/htoprc --save   # 从 htop 迁移配置
```

### 批处理与脚本

```bash
gander -n 5 -d 1000                        # 输出 5 次文本采样（每秒一次）
gander --json --limit 10                   # 输出一次 JSON 快照（前 10 行）
gander -n 1 --sort PERCENT_MEM --limit 20  # 按内存排序取前 20 个进程
gander -F "python|node"                    # 大小写不敏感的固定字符串过滤
gander --json --threads --limit 20         # 包含每线程一行
gander --json -n 2 -d 1000 | jq -s '.'     # 收集多次 JSON 快照
```

> [!TIP]
> 过滤词（`-F` / `--filter`）是**大小写不敏感的固定字符串**，用 `|` 分隔，不是正则表达式。运行 `gander --help` 查看完整参数。

批处理会先进行一次不输出的预热间隔，再输出指定次数的快照（`-n` 仅计实际输出次数）。无法获取的基础资源指标在 JSON 中为 `null`，并在 `availability` 中给出状态（`available`、`warming_up`、`permission_denied`、`unsupported` 或 `read_error`）；文本和 TUI 中显示 `-`，真实零值仍保留为数值：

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

完整数据契约见 [docs/METRICS.md](docs/METRICS.md) 与 [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md)。

## 配置

| 项目 | 路径 / 说明 |
|---|---|
| 配置文件 | `$GANDER_CONFIG`，否则为 `$XDG_CONFIG_HOME/gander/config.toml`（回退：`~/.config/gander/config.toml`） |
| 搜索 / 过滤历史 | `$XDG_STATE_HOME/gander/`（回退：`~/.local/state/gander/`） |
| 保存方式 | 仅在正常退出时原子替换写入；文件无效时报错且不覆盖原文件 |
| 初始标签页 | 首次启动为 `CPU`、`Memory`、`All`（已有或导入的标签页保持不变） |
| 核心网格上限 | `system_cores_max`（`0` 为自适应高度；截断时显示如 `64/128 cores`），也可在 `F2` → Display 中调整 |
| 配色主题（`color_scheme`） | `gander`、`default`、`monochrome`、`midnight`、`classic`、`verdant`、`paper` *（浅色）*、`quiet` |

## Linux 专用数据

可在 `F2` → Columns 或 `F2` → Header 中启用。未测量的值显示 `-`，不会显示为 `0`。

| 指标 / Meter | 数据来源 | 说明 |
|---|---|---|
| `M_PSS`、`M_EPSS`、`M_PRIVATE`、`M_SWAP` | `smaps_rollup` | 按需读取 |
| `GPU%`、`GPU_TIME` | `drm-usage-stats` | 无需厂商 SDK |
| `CPUD%`、`IOD%`、`SWPD%` | TASKSTATS 延迟统计 | 需要 `CAP_NET_ADMIN` |
| `CONTAINER`、`CGROUP` | cgroup 路径 + PID namespace | 容器身份识别 |
| `PSI`、`Zram`、`Zswap`、`HugePages` | `/proc` 与 sysfs | 可选表头 meter |

实现细节见 [docs/DESIGN.md](docs/DESIGN.md) 和 [docs/PORTABILITY.md](docs/PORTABILITY.md)。

## 常见问题

<details>
<summary><b>gander 能直接替代 htop 吗？</b></summary>

能，也不完全是。它读取同样的系统数据，保留 `htop` 按键，并可导入现有 `htoprc`。默认 `panels` 布局刻意不同于 `htop`，以便在列表旁直接查看选中进程；随时按 `L` 即可切回经典全宽布局。

</details>

<details>
<summary><b>支持 Windows 吗？</b></summary>

不支持。目前有三个实时后端：`/proc`（Linux）、`sysctl`/Mach/`libproc`（macOS）与 `sysctl`/`libkvm`（FreeBSD）。

</details>

<details>
<summary><b>为什么 crates.io 上的包叫 <code>gander-bin</code>？</b></summary>

因为 crates.io 上的 `gander` 已被一个无关且早已 yank 的 crate 占用。安装后的命令名仍然是 `gander`。

</details>

<details>
<summary><b>为什么不用 ncurses？</b></summary>

渲染基于 [ratatui](https://ratatui.rs) 与 [crossterm](https://github.com/crossterm-rs/crossterm)，构建和运行都无需 `ncurses` 开发头文件。

</details>

<details>
<summary><b>能用在脚本或监控流水线里吗？</b></summary>

可以。`--json`、`-n`、`--sort`、`--filter`、`--limit` 和 `--threads` 均可脱离 TUI 直接运行。

</details>

## 开发

工作区包含四个 crate：

| Crate | 职责 |
|---|---|
| `gander-core` | 平台采样、解析、进程模型与操作 |
| `gander-config` | TOML 设置、历史持久化与 `htoprc` 导入 |
| `gander-tui` | 渲染、布局、输入处理与运行时 |
| `gander-bin` | 命令行解析、批处理输出与可执行文件 |

```bash
cargo build --locked
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo bench -p gander-core
```

> [!NOTE]
> macOS 实时测试会读取系统进程表，可能需要在非受限沙箱中运行。

完整开发与评审流程见 [CONTRIBUTING.md](CONTRIBUTING.md)。

## 文档

| 文档 | 内容 |
|---|---|
| [docs/KEYS.md](docs/KEYS.md) | 完整按键表、详情面板与批处理模式 |
| [docs/LAYOUT.md](docs/LAYOUT.md) | `panels` 布局与窄终端降级 |
| [docs/METRICS.md](docs/METRICS.md) | 指标可用性状态、CPU 单位与 JSON 契约 |
| [docs/PORTABILITY.md](docs/PORTABILITY.md) | 后端矩阵与平台限制 |
| [docs/DESIGN.md](docs/DESIGN.md) | 架构与数据模型 |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | 可复现的 PTY 性能基准协议 |
| [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) | 未发布版本的迁移说明 |
| [docs/SIGNING.md](docs/SIGNING.md) | 软件源签名密钥与轮换 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 已完成里程碑与后续计划 |
| [assets/README.md](assets/README.md) | 截图、录屏脚本与重新生成步骤 |
| [CHANGELOG.md](CHANGELOG.md) | 版本历史 |

## 参与贡献与安全

欢迎提交 bug 报告、平台观察结果和聚焦的 pull request，请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。

安全漏洞请按照 [SECURITY.md](SECURITY.md) 私下报告，不要创建公开 issue。

## 许可证

采用 [GPL-2.0-or-later](LICENSE) 许可证。`gander` 的行为、按键绑定和列语义源自 `htop`；衍生作品请保持许可证兼容并注明出处。

---

<div align="center">
  <sub>基于 <a href="https://ratatui.rs">ratatui</a> 与 <a href="https://github.com/crossterm-rs/crossterm">crossterm</a> 构建 · <a href="#gander">返回顶部 ↑</a></sub>
</div>
