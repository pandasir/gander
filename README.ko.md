<div align="center">

# gander

**Rust로 작성된 크로스 플랫폼 대화형 프로세스 뷰어.**<br>
`htop`의 익숙한 조작감은 유지하면서, 선택한 프로세스 상세 패널을 화면에 계속 띄워 둡니다.

<p>
  <a href="https://github.com/pandasir/gander/actions/workflows/ci.yml"><img src="https://github.com/pandasir/gander/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/v/release/pandasir/gander?style=flat-square&label=release" alt="Release" /></a>
  <a href="https://github.com/pandasir/gander/releases"><img src="https://img.shields.io/github/downloads/pandasir/gander/total?style=flat-square&label=downloads" alt="Downloads" /></a>
  <a href="https://crates.io/crates/gander-bin"><img src="https://img.shields.io/crates/v/gander-bin?style=flat-square&label=crates.io" alt="crates.io" /></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/rust-1.89%2B-orange?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.89+" /></a>
  <a href="#플랫폼-지원"><img src="https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20FreeBSD-informational?style=flat-square" alt="Platforms" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--2.0--or--later-blue?style=flat-square" alt="License: GPL-2.0-or-later" /></a>
</p>

<p>
  <a href="README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.ja.md">日本語</a> ·
  <b>한국어</b>
</p>

<p>
  <a href="#주요-기능">주요 기능</a> ·
  <a href="#설치">설치</a> ·
  <a href="#빠른-시작">빠른 시작</a> ·
  <a href="#화면과-키-조작">키 조작</a> ·
  <a href="#설정">설정</a> ·
  <a href="#문서">문서</a>
</p>

<p>
  <a href="https://pandasir.github.io/gander/">웹사이트</a> ·
  <a href="https://pandasir.github.io/gander/vs-htop.html">vs htop</a> ·
  <a href="https://pandasir.github.io/gander/vs-btop.html">vs btop</a> ·
  <a href="https://pandasir.github.io/gander/vs-bottom.html">vs bottom</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-macos.html">macOS</a> ·
  <a href="https://pandasir.github.io/gander/htop-for-freebsd.html">FreeBSD</a> ·
  <a href="https://pandasir.github.io/gander/json-process-list.html">JSON 모드</a>
</p>

<br>

<img src="assets/demo.gif" alt="gander 데모: 실시간 인스펙터로 프로세스 선택, 트리 보기 전환, L 키로 클래식 htop 레이아웃 전환" width="900" />

</div>

---

**gander**는 Linux, macOS, FreeBSD에서 실행 중인 프로세스와 리소스 사용량을 보여 줍니다. 대부분의 `htop` 키 바인딩을 유지하고 기존 `htoprc`를 가져올 수 있어 새로 익힐 부담이 적으며, 실시간 인스펙터가 포함된 3열 `panels` 레이아웃과 스크립트 친화적인 `--json` 배치 모드를 제공합니다.

[ratatui](https://ratatui.rs)와 [crossterm](https://github.com/crossterm-rs/crossterm)으로 제작되어 `ncurses` 개발 헤더가 필요하지 않습니다.

## 주요 기능

- **실시간 프로세스 인스펙터(`panels` 레이아웃)** — 왼쪽에 간결한 시스템 정보 열, 가운데에 프로세스 표, 오른쪽에 선택 행을 따라가는 상세 패널을 두어 목록을 떠나지 않고도 명령줄, 상태, CPU, 메모리, 실행 시간을 확인합니다.
- **언제든 클래식 `htop` 레이아웃 전환(`L`)** — `panels`와 전체 너비 `htop` 레이아웃을 오가며 선택을 기억합니다. 코어별 헤더는 htop의 계단식 배치(줄당 1/2/4/8코어)를 따르므로 128코어 머신도 65줄이 아닌 9줄만 사용합니다.
- **익숙한 `htop` 사용성** — 탐색, 트리, 정렬, 시그널, 필터 키를 유지하며 `--import-htoprc`로 기존 설정을 가져올 수 있습니다.
- **백그라운드 샘플링** — 렌더링 스레드와 분리된 불변 스냅샷을 읽어 지표가 갱신되는 동안에도 입력 반응성을 유지합니다.
- **스크립트용 배치 모드** — `--json`, `-n`, `--sort`, `--filter`, `--limit`, `--threads`를 TUI 없이 사용할 수 있습니다. 얻을 수 없는 지표는 0 대신 `null`로 내보내고 `availability`에 이유를 기록합니다.
- **네이티브 플랫폼 백엔드** — Linux는 `/proc`, macOS는 `sysctl`/Mach/`libproc`, FreeBSD는 `sysctl`/`libkvm`을 직접 읽습니다.
- **깊이 있는 Linux 텔레메트리** — PSS/EPSS, PSI, zram/zswap, GPU 사용률(`drm-usage-stats`), TASKSTATS 지연 통계, 컨테이너 식별 정보를 선택 열이나 미터로 제공합니다.
- **탭 및 테마** — 새 설정은 열과 정렬이 독립된 `CPU`, `Memory`, `All` 탭과 8가지 기본 색 테마(라이트 테마 `paper` 포함)를 제공합니다.

## 화면과 키 조작

| `panels`(기본) | `htop`(`L`) | 트리 보기(`t`) |
|:---:|:---:|:---:|
| ![panels 레이아웃](assets/screenshot-panels.png) | ![htop 레이아웃](assets/screenshot-htop.png) | ![트리 보기](assets/screenshot-tree.png) |

<details open>
<summary><b>필수 키</b></summary>

| 키 | 동작 |
|---|---|
| `F1` / `h` / `?` | 도움말 |
| `F2` | 설정(Header, Columns, Tabs, Display, Colors) |
| `F3` / `/` | 증분 검색 |
| `F4` / `\` | 증분 필터(확정 후에도 일치 개수와 함께 표시 유지) |
| `F5` / `t` | 트리 보기 전환(`*`로 전체 접기/펼치기) |
| `F6` | 정렬 선택기(`<` / `>`로 열 변경, `I`로 순서 반전) |
| `u` | 검색 가능한 사용자 선택기 |
| `w` | 창 너비에 맞춰 줄바꿈하는 전체 명령줄 보기 |
| `F9` / `k` | 시그널 전송(태그된 프로세스 또는 선택 행) |
| `F10` / `q` | 설정 저장 후 종료(`Ctrl-C`는 저장 없이 종료 코드 130으로 즉시 종료) |

</details>

| 키 | gander에서의 동작(`htop`과 다른 점) |
|---|---|
| `L` | `panels`와 `htop` 레이아웃 전환 |
| `B` / `V` | `panels` 레이아웃에서 시스템 사이드바 / 인스펙터 토글 |
| `m` | 선택한 헤더 미터의 표시 모드 전환 |
| `[` / `]` | 샘플링 느리게 / 빠르게(트리 보기에서 `+` / `-`는 하위 트리 접기/펼치기) |
| `Shift+Left` / `Shift+Right` | 헤더 미터 커서 이동 |

전체 키 바인딩(CPU 선호도, I/O 우선순위, 환경 변수, 열린 파일, 파일 잠금, 보안 컨텍스트 패널 포함)은 [docs/KEYS.md](docs/KEYS.md), 좁은 터미널에서의 축소 규칙은 [docs/LAYOUT.md](docs/LAYOUT.md)를 참고하세요.

## 다른 도구와 비교

| 기능 | gander | htop | btop | bottom |
|---|:---:|:---:|:---:|:---:|
| 터미널 UI | 있음 | 있음 | 있음 | 있음 |
| Linux / macOS / FreeBSD | 모두 | 모두 | 일부 | 모두 |
| `htop` 키 바인딩 유지 | 예 | — | 아니오 | 아니오 |
| 기존 `htoprc` 가져오기 | 예 | — | 아니오 | 아니오 |
| 목록 옆에 선택 프로세스 인스펙터 표시 | 예 | 아니오 | 아니오 | 아니오 |
| `htop`이 아닌 레이아웃 | `panels` | — | 있음 | 있음 |
| `--json` 배치 모드 | 예 | 없음 | 없음 | 없음 |

실제 사용에서 차이가 나는 부분은 마지막 두 줄입니다. `gander`는 별도 화면으로 이동하지 않고도 표 옆에서 상세 정보를 바로 확인할 수 있으며, 클래식 `htop` 배치가 필요하면 `L`로 즉시 돌아갑니다.

## 플랫폼 지원

| 기능 | Linux | macOS | FreeBSD |
|---|:---:|:---:|:---:|
| 프로세스, CPU, 메모리 보기 | 지원 | 지원 | 지원 |
| 호스트 전체 네트워크 전송 속도 | 지원 | 지원 | 지원 |
| 호스트 전체 디스크 전송 속도(`DiskIO`) | 지원 | — | 지원 |
| 컨테이너 정보 열 | 지원 | — | — |
| PSS / GPU / 지연 통계 열 | 지원 | — | — |
| CPU 선호도 편집 | 지원 | 힌트만 제공 | 지원 |

다른 Unix 타깃도 컴파일될 수 있으나 라이브 백엔드는 없습니다. Windows는 지원하지 않습니다. 자세한 내용은 [docs/PORTABILITY.md](docs/PORTABILITY.md)를 참고하세요.

## 설치

### 빠른 설치

| 플랫폼 / 방법 | 명령 |
|---|---|
| **Homebrew**(macOS) | `brew install pandasir/tap/gander` |
| **Debian / Ubuntu** | `sudo apt install gander` *(아래 저장소 설정 필요)* |
| **Fedora / RHEL / Rocky / Alma** | `sudo dnf install gander` *(아래 저장소 설정 필요)* |
| **crates.io**(Rust 1.89+) | `cargo install gander-bin` |
| **Arch Linux**(소스 빌드) | `git clone https://github.com/pandasir/gander && cd gander/packaging/aur && makepkg -si` |

> [!NOTE]
> crates.io에서는 관련 없고 이미 yank된 크레이트가 `gander` 이름을 점유하고 있어 패키지 이름이 `gander-bin`입니다. 설치되는 실행 명령은 그대로 `gander`입니다.

<details>
<summary><b>Debian / Ubuntu(APT) 및 Fedora / RHEL(DNF) 서명된 저장소</b></summary>

두 저장소 모두 GPG 서명되어 클라이언트가 검증합니다(`apt`는 `InRelease`, `dnf`는 `gpgcheck=1` 및 `repo_gpgcheck=1`).

```bash
# Debian, Ubuntu, Linux Mint 등
sudo mkdir -p /usr/share/keyrings
curl -fsSL https://pandasir.github.io/gander/gander.gpg \
  | sudo gpg --dearmor -o /usr/share/keyrings/gander.gpg
echo "deb [signed-by=/usr/share/keyrings/gander.gpg] https://pandasir.github.io/gander stable main" \
  | sudo tee /etc/apt/sources.list.d/gander.list
sudo apt update && sudo apt install gander

# Fedora, RHEL, Rocky, Alma, openSUSE 등
sudo rpm --import https://pandasir.github.io/gander/RPM-GPG-KEY-gander
sudo curl -fsSL https://pandasir.github.io/gander/gander.repo \
  -o /etc/yum.repos.d/gander.repo
sudo dnf install gander
```

저장소를 추가하지 않고 [GitHub Releases](https://github.com/pandasir/gander/releases)에서 내려받은 단일 패키지를 설치할 수도 있습니다.

```bash
sudo apt install ./gander_<version>-1_amd64.deb      # ARM 머신에서는 arm64
sudo dnf install ./gander-<version>-1.x86_64.rpm     # ARM 머신에서는 aarch64
```

모든 패키지는 `SHA256SUMS`에 포함됩니다.

</details>

<details>
<summary><b>미리 빌드된 바이너리(tar.gz + SHA-256)</b></summary>

[GitHub Releases](https://github.com/pandasir/gander/releases)에서 타깃에 맞는 압축 파일을 받으세요. 각 압축 파일에는 `.sha256` 체크섬 파일이 함께 제공됩니다.

| 플랫폼 | 타깃 |
|---|---|
| macOS(Apple Silicon) | `aarch64-apple-darwin` |
| macOS(Intel) | `x86_64-apple-darwin` |
| Linux(x86_64, glibc) | `x86_64-unknown-linux-gnu` |
| Linux(x86_64, 정적 musl) | `x86_64-unknown-linux-musl` |
| Linux(arm64, glibc) | `aarch64-unknown-linux-gnu` |
| Linux(arm64, 정적 musl) | `aarch64-unknown-linux-musl` |
| FreeBSD(x86_64) | `x86_64-unknown-freebsd` |

```bash
tar -xzf gander-<version>-<target>.tar.gz
mkdir -p ~/.local/bin
install -m755 gander-<version>-<target>/gander ~/.local/bin/gander
```

`musl` 빌드는 정적으로 링크되어 호스트 glibc에 의존하지 않습니다.

</details>

<details>
<summary><b>Arch Linux 안내</b></summary>

현재 공개된 AUR 패키지는 없습니다. 2026년 6월 [악성 패키지 사건](https://archlinux.org/news/active-aur-malicious-packages-incident/) 이후 AUR 계정 등록이 중단되었고, Arch DevOps 팀은 수동 계정 생성 절차도 없다고 밝혔습니다. `packaging/aur/`의 `PKGBUILD`는 등록 예정인 파일과 동일하므로 `makepkg -si`로 동일한 패키지를 소스에서 빌드할 수 있습니다.

</details>

<details>
<summary><b>소스에서 빌드</b></summary>

**Rust 1.89 이상**이 필요합니다. `ncurses`나 `libcurses` 개발 헤더는 필요하지 않습니다.

```bash
git clone https://github.com/pandasir/gander
cd gander
cargo install --locked --path crates/bin
```

설치 없이 바로 실행하려면:

```bash
cargo run --release -p gander-bin
```

</details>

## 빠른 시작

60초 만에 체험하기: 설치 후 `gander`를 실행하고, 방향키로 프로세스를 선택한 뒤, `L`로 클래식 `htop` 레이아웃을 전환하고 `q`로 종료합니다.

### 대화형 TUI

```bash
gander                                                # panels 레이아웃으로 실행
gander --delay 500                                    # 500 ms마다 샘플링
gander --import-htoprc ~/.config/htop/htoprc --save   # htop 설정 마이그레이션
```

### 배치 모드 및 스크립팅

```bash
gander -n 5 -d 1000                        # 1초 간격 텍스트 샘플 5회 출력
gander --json --limit 10                   # JSON 스냅샷 1회(상위 10개 행)
gander -n 1 --sort PERCENT_MEM --limit 20  # 메모리 사용률 상위 20개 프로세스
gander -F "python|node"                    # 대소문자 무시 고정 문자열 필터
gander --json --threads --limit 20         # 스레드별 행 포함
gander --json -n 2 -d 1000 | jq -s '.'     # 여러 JSON 스냅샷 수집
```

> [!TIP]
> 필터(`-F` / `--filter`)는 정규식이 아닌 `|`로 구분된 **대소문자 무시 고정 문자열**입니다. 전체 옵션은 `gander --help`로 확인하세요.

배치 모드는 첫 출력 전 출력되지 않는 워밍업 간격을 한 번 거칩니다(`-n`은 출력된 스냅샷 수만 셉니다). 얻을 수 없는 기본 리소스 지표는 JSON에서 `null`로 표시되고 `availability`에 상태(`available`, `warming_up`, `permission_denied`, `unsupported`, `read_error`)가 기록되며, 텍스트와 TUI에서는 `-`로 표시됩니다. 실제 0은 숫자 그대로 유지됩니다.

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

전체 데이터 계약은 [docs/METRICS.md](docs/METRICS.md)와 [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md)를 참고하세요.

## 설정

| 항목 | 경로 / 설명 |
|---|---|
| 설정 파일 | `$GANDER_CONFIG`, 없으면 `$XDG_CONFIG_HOME/gander/config.toml`(기본값: `~/.config/gander/config.toml`) |
| 검색 / 필터 기록 | `$XDG_STATE_HOME/gander/`(기본값: `~/.local/state/gander/`) |
| 저장 동작 | 정상 종료 시에만 원자적으로 교체 저장; 잘못된 파일은 덮어쓰지 않고 오류 보고 |
| 기본 탭 | 신규 설치 시 `CPU`, `Memory`, `All`(기존·가져온 탭은 유지) |
| 코어 그리드 상한 | `system_cores_max`(`0` = 자동 맞춤; 잘릴 경우 `64/128 cores`처럼 표시). `F2` → Display에서도 변경 가능 |
| 색 테마(`color_scheme`) | `gander`, `default`, `monochrome`, `midnight`, `classic`, `verdant`, `paper` *(라이트)*, `quiet` |

## Linux 전용 데이터

`F2` → Columns 또는 `F2` → Header에서 활성화할 수 있습니다. 측정되지 않은 값은 `0`이 아닌 `-`로 표시됩니다.

| 지표 / 미터 | 소스 | 비고 |
|---|---|---|
| `M_PSS`, `M_EPSS`, `M_PRIVATE`, `M_SWAP` | `smaps_rollup` | 필요 시 읽기 |
| `GPU%`, `GPU_TIME` | `drm-usage-stats` | 벤더 SDK 불필요 |
| `CPUD%`, `IOD%`, `SWPD%` | TASKSTATS 지연 통계 | `CAP_NET_ADMIN` 필요 |
| `CONTAINER`, `CGROUP` | cgroup 경로 + PID 네임스페이스 | 컨테이너 식별 |
| `PSI`, `Zram`, `Zswap`, `HugePages` | `/proc` 및 sysfs | 선택형 헤더 미터 |

구현 세부 사항은 [docs/DESIGN.md](docs/DESIGN.md)와 [docs/PORTABILITY.md](docs/PORTABILITY.md)를 참고하세요.

## 자주 묻는 질문

<details>
<summary><b>gander는 htop을 완전히 대체할 수 있나요?</b></summary>

그렇기도 하고 아니기도 합니다. 같은 시스템 데이터를 읽고 `htop` 키를 유지하며 `htoprc`도 가져올 수 있습니다. 기본 `panels` 레이아웃은 목록 옆에서 선택 프로세스를 바로 보기 위해 의도적으로 다르게 설계되었으며, `L`로 언제든 기존 전체 너비 레이아웃으로 전환할 수 있습니다.

</details>

<details>
<summary><b>Windows에서도 동작하나요?</b></summary>

아니요. 세 가지 라이브 백엔드는 `/proc`(Linux), `sysctl`/Mach/`libproc`(macOS), `sysctl`/`libkvm`(FreeBSD)입니다.

</details>

<details>
<summary><b>crates.io 패키지 이름이 <code>gander-bin</code>인 이유는 무엇인가요?</b></summary>

crates.io의 `gander` 이름이 관련 없는 오래전 yank된 크레이트에 사용되고 있기 때문입니다. 설치되는 명령은 여전히 `gander`입니다.

</details>

<details>
<summary><b>왜 ncurses를 사용하지 않나요?</b></summary>

[ratatui](https://ratatui.rs)와 [crossterm](https://github.com/crossterm-rs/crossterm)으로 렌더링하므로 빌드나 실행에 `ncurses` 개발 헤더가 필요하지 않습니다.

</details>

<details>
<summary><b>스크립트나 모니터링 파이프라인에서 사용할 수 있나요?</b></summary>

예. `--json`, `-n`, `--sort`, `--filter`, `--limit`, `--threads` 모두 TUI 없이 실행됩니다.

</details>

## 개발

워크스페이스는 4개의 crate로 구성됩니다.

| Crate | 역할 |
|---|---|
| `gander-core` | 플랫폼별 샘플링, 파싱, 프로세스 모델 및 작업 |
| `gander-config` | TOML 설정, 기록 저장 및 `htoprc` 가져오기 |
| `gander-tui` | 렌더링, 레이아웃, 입력 처리 및 런타임 |
| `gander-bin` | CLI 인자 파싱, 배치 출력 및 실행 파일 |

```bash
cargo build --locked
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo bench -p gander-core
```

> [!NOTE]
> macOS 실시간 테스트는 시스템 프로세스 테이블을 읽으므로 제한된 샌드박스 밖에서 실행해야 할 수 있습니다.

전체 개발 및 리뷰 절차는 [CONTRIBUTING.md](CONTRIBUTING.md)를 참고하세요.

## 문서

| 문서 | 내용 |
|---|---|
| [docs/KEYS.md](docs/KEYS.md) | 전체 키 바인딩, 정보 패널 및 배치 모드 |
| [docs/LAYOUT.md](docs/LAYOUT.md) | `panels` 레이아웃 및 좁은 터미널 축소 규칙 |
| [docs/METRICS.md](docs/METRICS.md) | 지표 가용성 상태, CPU 단위 및 JSON 계약 |
| [docs/PORTABILITY.md](docs/PORTABILITY.md) | 백엔드 매트릭스 및 플랫폼 제한 |
| [docs/DESIGN.md](docs/DESIGN.md) | 아키텍처 및 데이터 모델 |
| [docs/PERFORMANCE.md](docs/PERFORMANCE.md) | 재현 가능한 PTY 벤치마크 프로토콜 |
| [docs/RELEASE-NOTES.md](docs/RELEASE-NOTES.md) | 미릴리스 마이그레이션 안내 |
| [docs/SIGNING.md](docs/SIGNING.md) | 저장소 서명 키 및 교체 절차 |
| [docs/ROADMAP.md](docs/ROADMAP.md) | 완료된 마일스톤 및 향후 계획 |
| [assets/README.md](assets/README.md) | 스크린샷, 데모 스크립트 및 재생성 방법 |
| [CHANGELOG.md](CHANGELOG.md) | 릴리스 이력 |

## 기여 및 보안

버그 보고, 플랫폼별 동작 보고, 범위를 좁힌 풀 리퀘스트를 환영합니다. 먼저 [CONTRIBUTING.md](CONTRIBUTING.md)를 참고하세요.

보안 취약점은 공개 이슈를 열지 말고 [SECURITY.md](SECURITY.md)에 따라 비공개로 보고해 주세요.

## 라이선스

[GPL-2.0-or-later](LICENSE) 라이선스를 따릅니다. `gander`의 동작, 키 바인딩, 열 의미는 `htop`에서 비롯되었으며, 파생물은 호환 라이선스를 유지하고 출처를 명시해야 합니다.

---

<div align="center">
  <sub><a href="https://ratatui.rs">ratatui</a>와 <a href="https://github.com/crossterm-rs/crossterm">crossterm</a>으로 제작 · <a href="#gander">맨 위로 ↑</a></sub>
</div>
