# Tasks

## 1. Linux 计时和调度字段

- [x] 1.1 在第 1 阶段恢复构建后，用 `cargo check --locked --workspace` 确认当前目标能编译，作为功能回归起点。
- [x] 1.2 扩展 `fixture_scan.rs` 和 `linux/parse.rs` 的整机、每核样本，修正 `guest` 与 `guest_nice` 重复计时。双核样本断言总增量 200、主机 50%、任务 100%、归一化 50%，另测 nice 访客和无访客字段的旧格式。
- [x] 1.3 扩展 `parse_stat`、`StatFields` 和 `fill_row`，按项读取第 39、41 字段。在进程和线程样本验证 CPU 0、策略 0、CPU 7、策略 2，以及带右括号的名称、短记录、单字段缺失和越界值。检查已有 CPU 和 RSS 仍可用。
- [x] 1.4 在 TUI 列与仪表测试中验证正常策略显示 `other`、策略 2 显示 `rr`、未知编号显示 `?`、缺失显示 `-`。验证 nice 60 含访客 40、空闲 40 时，分段占比为 20%、40% 和 40%。用同一任务样本验证批量文本和 JSON 的普通 CPU 与 TUI 一致。

## 2. 线程 CPU 基线

- [x] 2.1 分别在 Darwin 和 FreeBSD 关闭线程采集时清除线程历史。用连续开、关两轮、重新开启的采样序列验证首个可读线程为 `warming_up`，进程仍有有效 CPU，随后 1 秒内 0.25 CPU 秒得到 25%，空闲区间得到有效零。
- [x] 2.2 在后端测试和 `thread_cpu_fixture.rs` 补充身份变化、计数回退和重新开启后的有效性断言。运行 `cargo test --locked -p gander-core --test thread_cpu_fixture`，验证预热与有效空闲的内部零具有不同状态，TUI 和 JSON 分别显示 `-` 与 `null` 或数值零。

## 3. 排序与隐藏指标采集

- [x] 3.1 在 `table.rs` 实现 `STATE` 字节比较。用 PID 1、2、3 对应状态 S、R、R 的样本验证升序 `2,3,1`、降序 `1,2,3`，并在批量排序测试中验证 `--sort STATE --limit 1` 选中 PID 2。
- [x] 3.2 修正 `m3_fixture.rs` 的 `unread_pss_sorts_as_unknown`，让 PID 2 的实测零排在 PID 1 的缺失值之前。重命名并扩展 TUI 的 `unread_delay_rows_sort_with_zero_not_above`，以双向断言实际覆盖零值和缺失值。
- [x] 3.3 在共用排序路径中判断调度字段和九个 Linux 可选指标的可用性。在 `metric_validity.rs` 覆盖 PSS、EPSS、私有内存、交换量、GPU 百分比与时间、三类延迟，逐项断言升降序缺失置后、同值和缺失组身份顺序稳定。
- [x] 3.4 让 `App::scan_options` 合并当前列和排序键需求，补齐鼠标表头切换后的设置发布。在 Linux 测试中验证 F6 确认、取消、标签切换、配置恢复及点击表头时的三个采集开关，检查屏外最大值参与完整排序，切走后停读已无需求的指标。

## 4. 子树与选择安全

- [x] 4.1 修正 `tree::subtree` 的进程父子关系与去重遍历。在 `tree.rs` 复现多个同 PID 线程排在进程之后、孤立线程、自环及带分支的环，断言每个可达进程恰好出现一次且输入顺序不影响集合。
- [x] 4.2 在 `tag_with_children` 解析同 PID 线程的所属进程，按进程实例添加标签。用 `monitoring_tests.rs` 验证从进程 10 或其线程按 `c` 都加上 10、11、12 和折叠后代 13，保留已有标签，另测 Linux 独立 TID 的单行目标。
- [x] 4.3 在 `safety_tests.rs` 验证同 PID 线程排序、过滤和切换标签后仍选中原线程，折叠后回退到最近可见进程。打开信号选择器后模拟 PID 复用，断言标签过期且冻结目标仍指向原实例。

## 5. 跨模块验收

- [x] 5.1 在 Linux 运行 `cargo test --locked -p gander-core --test fixture_scan --test m3_fixture --test metric_validity` 和 `cargo test --locked -p gander-tui -p gander-bin`，确认默认采集、隐藏排序键、树视图与批量导出通过。
- [x] 5.2 分别在 macOS 和 FreeBSD 运行 `cargo test --locked -p gander-core --test threads_live_darwin` 与 `cargo test --locked -p gander-core --test freebsd_live`，检查各自主机的线程测试实际执行并通过。
- [x] 5.3 在支持的三平台运行 `cargo test --locked --workspace` 和 `cargo clippy --locked --workspace --all-targets -- -D warnings`，记录系统版本、实际执行的测试及结果，供第 3 阶段对照。

## 验收记录

| 运行环境 | 专项测试 | 工作区通过 / 失败 / 忽略 | Clippy 全目标严格检查 |
| --- | --- | --- | --- |
| macOS 15.7.1 ARM64，Rust 1.99.1 | `threads_live_darwin` 通过 18 项，忽略 1 项 | 520 / 0 / 1 | 通过 |
| Linux 7.0.14-linuxkit aarch64，Docker，Rust 1.99.1 | `fixture_scan`、`m3_fixture`、`metric_validity` 通过 30 项，TUI 与 CLI 通过 264 项 | 524 / 0 / 1 | 通过 |
| FreeBSD 14.5-RELEASE arm64，QEMU/HVF，Rust 1.98.1 | `freebsd_live` 通过 20 项 | 502 / 0 / 0 | 通过 |

- 工作区列为最终版 `cargo test --locked --workspace` 的结果，已包含专项测试。Linux 和 macOS 的忽略项为供其他用例启动的 `helper_spawns_threads`。Clippy 使用 `--locked --workspace --all-targets -- -D warnings`。
- FreeBSD 全量测试首次运行发现过滤用例依赖构建路径包含项目名。改用测试目标名和本进程 PID 校验后，在原目录 `/work/build` 复测通过。
- 双核访客样本的总增量从 300 修正为 200 tick，主机占用率 50%，任务普通 CPU 100%，归一化 CPU 50%。Linux 隐藏 PSS 排序用例确认屏外最大值排首位，点击 CPU 表头后停止额外采集。
- 另通过 macOS ARM64、Linux x86_64 与 FreeBSD x86_64 的全工作区 `cargo check --locked --workspace --all-targets` 目标检查，改动文件格式及 `git diff --check` 通过。
