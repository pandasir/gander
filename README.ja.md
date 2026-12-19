<div align="center">

# gander

**Rust で書かれたクロスプラットフォーム対話型プロセスビューア。**<br>
`htop` の操作感はそのままに、選択中のプロセス詳細パネルを常に画面に表示します。

<p>
  <a href="https://github.com/pandasir/gander/actions/workflows/ci.yml"><img src="https://github.com/pandasir/gander/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/v/release/pandasir/gander?style=flat-square&label=release" alt="Release" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/downloads/pandasir/gander/total?style=flat-square&label=downloads" alt="Downloads" /></a>
  <a href="https://crates.io/crates/gander-bin"><img src="https://img.shields.io/crates/v/gander-bin?style=flat-square&label=crates.io" alt="crates.io" /></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.89%2B-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" /></a>
  <a href="#対応プラットフォーム"><img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20FreeBSD-informational?style=flat-square" alt="Platforms" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--2.0--or--later-blue?style=flat-square" alt="License: GPL-2.0-or-later" /></a>
</p>

<p>
  <a href="README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <b>日本語</b> ·
  <a href="README.ko.md">한국어</a>
</p>

<p>
  <a href="#特長">特長</a> ·
  <a href="#インストール">インストール</a> ·
  <a href="#クイックスタート">クイックスタート</a> ·
  <a href="#画面とキー操作">キー操作</a> ·
  <a href="#設定">設定</a> ·
  <a href="#ドキュメント">ドキュメント</a>
</p>

<p>
  <a href="https://pandasir.github.io/gander/">サイト</a> ·
  <a href="https://pandasir.github.io/gander/vs-htop.html">vs htop</a> ·
  <a href="https://pandasir.github.io/gander/vs-btop.html">vs btop</a> ·
  <a href="https://pandasir.github.io/gander/vs-bottom.html">vs bottom</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-macos.html">macOS</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-freebsd.html">FreeBSD</a> ·
  <a href="https://pandasir.github.io/gander/json-process-list.html">JSON モード</a>
</p>

<br>

<img src="assets/demo.gif" alt="gander のデモ：プロセス選択時のライブインスペクタ、ツリー表示、L キーによる htop レイアウト切り替え" width="900" />

</div>

---

**gander** は Linux・macOS・FreeBSD 上で実行中のプロセスとリソース消費量を表示します。`htop` のキーバインドの多くを引き継ぎ、既存の `htoprc` を取り込めるため覚え直す手間が少なく、3 カラムの `panels` レイアウト（ライブインスペクタ付き）とスクリプト向けの `--json` バッチモードを備えています。

[ratatui](https://ratatui.rs) と [crossterm](https://github.com/crossterm-rs/crossterm) で構築されており、`ncurses` の開発ヘッダーは不要です。

## 特長

- **ライブインスペクタ（`panels` レイアウト）** — 左にコンパクトなシステム欄、中央にプロセステーブル、右に選択中のプロセスを追従する詳細パネルを配置し、一覧から離れずにコマンドライン・状態・CPU・メモリ・実行時間を確認できます。
- **いつでも従来の `htop` レイアウトへ（`L`）** — `panels` と全幅 `htop` レイアウトを即座に切り替え、選択を記憶します。CPU ヘッダーは htop と同じ階段配置（1/2/4/8 コア/行）のため、128 コア機でも 65 行ではなく 9 行で収まります。
- **慣れ親しんだ `htop` の操作感** — ナビゲーション、ツリー、ソート、シグナル、フィルターのキーを維持し、`--import-htoprc` で既存設定を移行できます。
- **バックグラウンドサンプリング** — 描画スレッドと分離されたスナップショット参照により、メトリクス更新中も操作が軽快です。
- **スクリプト向けバッチモード** — `--json`、`-n`、`--sort`、`--filter`、`--limit`、`--threads` を TUI なしで利用可能。取得不能な指標はゼロで埋めず `null` とし、`availability` に理由を出力します。
- **ネイティブバックエンド** — Linux は `/proc`、macOS は `sysctl`/Mach/`libproc`、FreeBSD は `sysctl`/`libkvm` を読み取ります。
- **充実した Linux テレメトリ** — PSS/EPSS、PSI、zram/zswap、GPU 使用率（`drm-usage-stats`）、TASKSTATS 遅延統計、コンテナ識別を追加列やメーターとして表示できます。
- **タブとテーマ** — 初期設定では独立した列・ソートを持つ `CPU`、`Memory`、`All` タブと、8 つの配色テーマ（ライトテーマ `paper` を含む）を提供します。

## 画面とキー操作

| `panels`（既定） | `htop`（`L`） | ツリー表示（`t`） |
|:---:|:---:|:---:|
| ![panels レイアウト](assets/screenshot-panels.png) | ![htop レイアウト](assets/screenshot-htop.png) | ![ツリー表示](assets/screenshot-tree.png) |

<details open>
<summary><b>主なキー</b></summary>

| キー | 操作 |
|---|---|
| `F1` / `h` / `?` | ヘルプ |
| `F2` | 設定（Header、Columns、Tabs、Display、Colors） |
| `F3` / `/` | インクリメンタル検索 |
| `F4` / `\` | インクリメンタルフィルター（確定後も一致件数を表示） |
| `F5` / `t` | ツリー表示の切り替え（`*` で全体を展開/折りたたみ） |
| `F6` | ソート選択（`<` / `>` で列切り替え、`I` で順序反転） |
| `u` | 検索可能なユーザー選択 |
| `w` | ウィンドウ幅に合わせて折り返すフルコマンド表示 |
| `F9` / `k` | シグナル送信（タグ付きプロセス、または選択行） |
| `F10` / `q` | 設定を保存して終了（`Ctrl-C` は保存せず終了コード 130 で即時終了） |

</details>

| キー | gander での動作（`htop` との違い） |
|---|---|
| `L` | `panels` と `htop` レイアウトの切り替え |
| `B` / `V` | `panels` レイアウトでシステム側欄 / インスペクタを表示切り替え |
| `m` | 選択中のヘッダーメーターの表示モード切り替え |
| `[` / `]` | サンプリングを遅く / 速くする（ツリー表示では `+` / `-` で展開/折りたたみ） |
| `Shift+Left` / `Shift+Right` | ヘッダーメーターのカーソル移動 |

全キーバインド（CPU アフィニティ、I/O 優先度、環境変数、開いているファイル、ファイルロック、セキュリティコンテキストの各パネルを含む）は [docs/KEYS.md](docs/KEYS.md)、狭い端末での縮退ルールは [docs/LAYOUT.md](docs/LAYOUT.md) を参照してください。

## 他のツールとの比較

| 機能 | gander | htop | btop | bottom |
|---|:---:|:---:|:---:|:---:|
| ターミナル UI | あり | あり | あり | あり |
| Linux / macOS / FreeBSD | すべて | すべて | 一部 | すべて |
| `htop` のキーバインドを継承 | する | — | しない | しない |
| 既存の `htoprc` を取り込み | できる | — | できない | できない |
| 一覧の横に選択中プロセスの詳細を表示 | あり | なし | なし | なし |
| `htop` 以外のレイアウト | `panels` | — | あり | あり |
| `--json` バッチモード | あり | なし | なし | なし |

日常使いでの違いは下 2 行です。`gander` は別画面を開かなくても表の隣にインスペクタを表示でき、従来の `htop` 配列に戻りたいときは `L` でいつでも切り替えられます。

## 対応プラットフォーム

| 機能 | Linux | macOS | FreeBSD |
|---|:---:|:---:|:---:|
| プロセス、CPU、メモリ表示 | 対応 | 対応 | 対応 |
| ホスト全体のネットワーク転送速度 | 対応 | 対応 | 対応 |
| ホスト全体のディスク転送速度（`DiskIO`） | 対応 | — | 対応 |
| コンテナ情報の列 | 対応 | — | — |
| PSS / GPU / 遅延統計の列 | 対応 | — | — |
| CPU アフィニティの編集 | 対応 | ヒントのみ | 対応 |

その他の Unix ターゲットでもコンパイルできる場合がありますが、ライブバックエンドはありません。Windows は非対応です。詳細は [docs/PORTABILITY.md](docs/PORTABILITY.md) を参照してください。

## インストール

### クイックインストール

| プラットフォーム / 方法 | コマンド |
|---|---|
| **Homebrew**（macOS） | `brew install pandasir/tap/gander` |
| **Debian / Ubuntu** | `sudo apt install gander` *（下記リポジトリ設定が必要）* |
| **Fedora / RHEL / Rocky / Alma** | `sudo dnf install gander` *（下記リポジトリ設定が必要）* |
| **crates.io**（Rust 1.89+） | `cargo install gander-bin` |
| **Arch Linux**（ソースビルド） | `git clone https://github.com/pandasir/gander && cd gander/packaging/aur && makepkg -si` |

> [!NOTE]
> crates.io では無関係で既に yank された crate が `gander` を使用しているため、パッケージ名は `gander-bin` です。インストールされるコマンド名は `gander` のままです。

<details>
<summary><b>Debian / Ubuntu（APT）および Fedora / RHEL（DNF）署名済みリポジトリ</b></summary>

両リポジトリは GPG 署名されており、クライアント側で検証されます（`apt` は `InRelease`、`dnf` は `gpgcheck=1` と `repo_gpgcheck=1`）。

```bash
# Debian、Ubuntu、Linux Mint など
sudo mkdir -p /usr/share/keyrings
curl -fsSL https://pandasir.github.io/gander/gander.gpg \
  | sudo gpg --dearmor -o /usr/share/keyrings/gander.gpg
echo "deb [signed-by=/usr/share/keyrings/gander.gpg] https://pandasir.github.io/gander stable main" \
  | sudo tee /etc/apt/sources.list.d/gander.list
sudo apt update && sudo apt install gander

# Fedora、RHEL、Rocky、Alma、openSUSE など
sudo rpm --import https://pandasir.github.io/gander/RPM-GPG-KEY-gander
sudo curl -fsSL https://pandasir.github.io/gander/gander.repo \
  -o /etc/yum.repos.d/gander.repo
sudo dnf install gander
```

リポジトリを追加せず、[GitHub Releases](https://github.com/pandasir/gander/releases) のパッケージを直接インストールすることもできます。

```bash
sudo apt install ./gander_<version>-1_amd64.deb      # ARM マシンでは arm64
sudo dnf install ./gander-<version>-1.x86_64.rpm     # ARM マシンでは aarch64
```

すべてのパッケージは `SHA256SUMS` に含まれています。

</details>

<details>
<summary><b>ビルド済みバイナリ（tar.gz + SHA-256）</b></summary>

[GitHub Releases](https://github.com/pandasir/gander/releases) から対象ターゲットのアーカイブをダウンロードしてください。各アーカイブに `.sha256` チェックサムファイルが付属しています。

| プラットフォーム | ターゲット |
|---|---|
| macOS（Apple Silicon） | `aarch64-apple-darwin` |
| macOS（Intel） | `x86_64-apple-darwin` |
| Linux（x86_64、glibc） | `x86_64-unknown-linux-gnu` |
| Linux（x86_64、静的 musl） | `x86_64-unknown-linux-musl` |
| Linux（arm64、glibc） | `aarch64-unknown-linux-gnu` |
| Linux（arm64、静的 musl） | `aarch64-unknown-linux-musl` |
| FreeBSD（x86_64） | `x86_64-unknown-freebsd` |

```bash
tar -xzf gander-<version>-<target>.tar.gz
mkdir -p ~/.local/bin
install -m755 gander-<version>-<target>/gander ~/.local/bin/gander
```

`musl` 版は静的リンクされており、ホストの glibc に依存しません。

</details>

<details>
<summary><b>Arch Linux に関する補足</b></summary>

現在、公開済みの AUR パッケージはありません。2026 年 6 月の[悪意のあるパッケージの事案](https://archlinux.org/news/active-aur-malicious-packages-incident/)以降、AUR のアカウント登録は閉鎖されたままであり、Arch DevOps チームは手動作成の手段もないと表明しています。`packaging/aur/` の `PKGBUILD` は公開予定のものと同一のため、`makepkg -si` で同じパッケージをソースからビルドできます。

</details>

<details>
<summary><b>ソースからビルド</b></summary>

**Rust 1.89 以降**が必要です。`ncurses` や `libcurses` の開発ヘッダーは不要です。

```bash
git clone https://github.com/pandasir/gander
cd gander
cargo install --locked --path crates/bin
```

インストールせずに実行する場合:

```bash
cargo run --release -p gander-bin
```

</details>

## クイックスタート

60 秒で試す：インストール後に `gander` を起動し、矢印キーでプロセスを選び、`L` で従来の `htop` レイアウトへ切り替え、`q` で終了します。

### 対話型 TUI

```bash
gander                                                # panels レイアウトで起動
gander --delay 500                                    # 500 ms ごとにサンプリング
gander --import-htoprc ~/.config/htop/htoprc --save   # htop 設定を移行
```

### バッチモード・スクリプト

```bash
gander -n 5 -d 1000                        # テキスト形式で 5 回出力（1 秒間隔）
gander --json --limit 10                   # JSON スナップショットを 1 回出力（上位 10 件）
gander -n 1 --sort PERCENT_MEM --limit 20  # メモリ使用率上位 20 件
gander -F "python|node"                    # 大文字小文字を区別しない固定文字列フィルター
gander --json --threads --limit 20         # スレッド単位の行を含める
gander --json -n 2 -d 1000 | jq -s '.'     # 複数の JSON スナップショットを配列化
```

> [!TIP]
> フィルター（`-F` / `--filter`）は正規表現ではなく、`|` 区切りの**大文字小文字を区別しない固定文字列**です。全オプションは `gander --help` を参照してください。

バッチモードは最初の出力前に非表示のウォームアップ間隔を 1 回置きます（`-n` は出力回数のみカウント）。取得できない基本リソース指標は JSON で `null` になり、`availability` に理由（`available`、`warming_up`、`permission_denied`、`unsupported`、`read_error`）が入ります。テキストおよび TUI では `-` と表示され、実測ゼロは数値のまま維持されます。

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

データ契約の詳細は [docs/METRICS.md](docs/METRICS.md) と [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) を参照してください。

## 設定

| 項目 | パス / 詳細 |
|---|---|
| 設定ファイル | `$GANDER_CONFIG`、未設定時は `$XDG_CONFIG_HOME/gander/config.toml`（フォールバック: `~/.config/gander/config.toml`） |
| 検索 / フィルター履歴 | `$XDG_STATE_HOME/gander/`（フォールバック: `~/.local/state/gander/`） |
| 保存挙動 | 正常終了時にアトミック置換で保存。無効な設定ファイルは上書きせずエラー報告 |
| 初期タブ | 新規設定は `CPU`、`Memory`、`All`（既存・インポート済みタブは維持） |
| コアグリッド上限 | `system_cores_max`（`0` = 自動調整、省略時は `64/128 cores` のように表示）。`F2` → Display からも変更可能 |
| カラーテーマ（`color_scheme`） | `gander`、`default`、`monochrome`、`midnight`、`classic`、`verdant`、`paper` *（ライト）*、`quiet` |

## Linux 固有のデータ

`F2` → Columns または `F2` → Header から有効にできます。未測定の値は `0` ではなく `-` と表示されます。

| 指標 / メーター | 取得元 | 備考 |
|---|---|---|
| `M_PSS`、`M_EPSS`、`M_PRIVATE`、`M_SWAP` | `smaps_rollup` | オンデマンド取得 |
| `GPU%`、`GPU_TIME` | `drm-usage-stats` | ベンダー SDK 不要 |
| `CPUD%`、`IOD%`、`SWPD%` | TASKSTATS 遅延統計 | `CAP_NET_ADMIN` が必要 |
| `CONTAINER`、`CGROUP` | cgroup パス + PID 名前空間 | コンテナ識別 |
| `PSI`、`Zram`、`Zswap`、`HugePages` | `/proc`・sysfs | オプションのヘッダーメーター |

実装の詳細は [docs/DESIGN.md](docs/DESIGN.md) と [docs/PORTABILITY.md](docs/PORTABILITY.md) を参照してください。

## よくある質問

<details>
<summary><b>gander は htop の完全な代替になりますか？</b></summary>

はい、かつ「いいえ」でもあります。同じシステムデータを読み取り、`htop` のキーを維持し、`htoprc` のインポートにも対応しています。既定の `panels` レイアウトは一覧の横に詳細を表示するために意図的に異なっていますが、`L` でいつでも従来の全幅レイアウトに戻せます。

</details>

<details>
<summary><b>Windows では動作しますか？</b></summary>

動作しません。ライブバックエンドは `/proc`（Linux）、`sysctl`/Mach/`libproc`（macOS）、`sysctl`/`libkvm`（FreeBSD）の 3 つです。

</details>

<details>
<summary><b>crates.io のパッケージ名が <code>gander-bin</code> なのはなぜですか？</b></summary>

crates.io 上の `gander` が無関係でとうに yank されたクレートに占有されているためです。インストールされるコマンド名は `gander` のままです。

</details>

<details>
<summary><b>なぜ ncurses を使わないのですか？</b></summary>

描画に [ratatui](https://ratatui.rs) と [crossterm](https://github.com/crossterm-rs/crossterm) を使っているため、ビルドにも実行にも `ncurses` 開発ヘッダーは不要です。

</details>

<details>
<summary><b>スクリプトや監視パイプラインで使えますか？</b></summary>

使えます。`--json`、`-n`、`--sort`、`--filter`、`--limit`、`--threads` はすべて TUI なしで実行できます。

</details>

## 開発

ワークスペースは 4 つの crate で構成されています。

| Crate | 役割 |
|---|---|
| `gander-core` | プラットフォームごとのサンプリング、解析、プロセスモデルと操作 |
| `gander-config` | TOML 設定、履歴の永続化、`htoprc` インポート |
| `gander-tui` | 描画、レイアウト、入力処理、ランタイム |
| `gander-bin` | CLI 引数解析、バッチ出力、実行ファイル |

```bash
cargo build --locked
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo bench -p gander-core
```

> [!NOTE]
> macOS の実システムテストはプロセステーブルを読み取るため、制限されたサンドボックス外での実行が必要な場合があります。

開発・レビュー手順の詳細は [CONTRIBUTING.md](CONTRIBUTING.md) を参照してください。

## ドキュメント

| ドキュメント | 内容 |
|---|---|
| [docs/KEYS.md](docs/KEYS.md) | 全キーバインド、情報パネル、バッチモード |
| [docs/LAYOUT.md](docs/LAYOUT.md) | `panels` レイアウトと狭い端末での縮退ルール |
| [docs/METRICS.md](docs/METRICS.md) | 指標の可用性ステータス、CPU 単位、JSON 契約 |
| [docs/PORTABILITY.md](docs/PORTABILITY.md) | バックエンド対応表とプラットフォーム制限 |
| [docs/DESIGN.md](docs/DESIGN.md) | アーキテクチャとデータモデル |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | 再現可能な PTY ベンチマーク手順 |
| [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) | 未リリース変更の移行メモ |
| [docs/SIGNING.md](docs/SIGNING.md) | リポジトリ署名鍵とローテーション |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 完了マイルストーンと今後の計画 |
| [assets/README.md](assets/README.md) | スクリーンショット、デモテープ、再生成手順 |
| [CHANGELOG.md](CHANGELOG.md) | リリース履歴 |

## コントリビュートとセキュリティ

バグ報告、各プラットフォームでの動作報告、焦点を絞ったプルリクエストを歓迎します。まずは [CONTRIBUTING.md](CONTRIBUTING.md) をお読みください。

セキュリティ上の脆弱性は公開 issue を立てず、[SECURITY.md](SECURITY.md) に従って非公開で報告してください。

## ライセンス

[GPL-2.0-or-later](LICENSE) でライセンスされています。`gander` の挙動・キーバインド・列の意味は `htop` に由来しており、派生物は互換ライセンスを維持し出典を明記してください。

---

<div align="center">
  <sub><a href="https://ratatui.rs">ratatui</a> と <a href="https://github.com/crossterm-rs/crossterm">crossterm</a> で構築 · <a href="#gander">トップへ戻る ↑</a></sub>
</div>
