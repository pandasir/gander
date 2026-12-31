# Tasks

## 1. 建立可复测的基准

- [x] 1.1 以 `phase-2-fix-metrics-sorting-and-tree-selection` 完成后的版本为基线，运行 `cargo test --locked -p gander-core`，确认字段解析、CPU 与线程切换用例通过。
- [x] 1.2 在测试或基准中为真实采样入口计数，确认能按轮记录 macOS 两类任务查询、`getsid` 与身份刷新次数，以及 Linux 单独读取进程和线程 `stat` 的分配次数。
- [x] 1.3 运行 `cargo bench --locked -p gander-core --bench scan` 和 `cargo bench --locked -p gander-core --bench metadata`，保存平台、版本、负载、进程和线程数、线程开关、调用及分配次数和耗时。确认 Linux 记录包含真实 `/proc`，macOS 记录包含原生采样。

## 2. macOS 任务读取与身份继承

- [x] 2.1 让 `read_rows` 复用 `task_all_info` 返回的任务数据。用可控返回值验证完整读取时零次回退，短读或失败时仅回退一次，两次失败时保留身份和准确的错误原因。
- [x] 2.2 对两条读取路径统一提取任务字段。用混合可读性的三进程用例核对 PID 0、线程数、运行数上限和零内核线程，验证原生优先级及进程、线程的时间单位。
- [x] 2.3 将当轮详情传给 `identity`，消除会话和 BSD 详情重查。覆盖缓存命中、过期、PID 复用及任务拒读，断言可读进程命中缓存时零次 `getsid`，其余情况每 PID 每轮至多一次。
- [x] 2.4 让线程行复用所属进程行，空线程列表沿用本轮任务可读性。扩展 `threads_live_darwin` 及单元测试，核对身份、终端、内存可用性和线程独立字段，并确认展开线程不会追加进程任务查询。
- [x] 2.5 在 macOS 实机对照两种 libproc 读取的稳定字段，核实每轮 N 个 PID、F 次合并读取失败时实际调用数为 N 和 F。更新 `docs/PORTABILITY.md` 的任务计数说明，使其与实测来源及回退规则一致。

## 3. Linux 进程与线程读取

- [x] 3.1 为 `read_stat_checked` 和 `read_thread_stat` 接入按工作线程复用的路径与输入缓冲。交替读取长短路径、变长记录和更新后的计数，验证字段值及预热后容量足够时路径和输入缓冲零新增分配。
- [x] 3.2 在内部保留 `io::Result`，在既有可选入口转换返回值。用固定样本和模拟错误验证文件消失、拒读、部分读取失败及 `InvalidData` 的行保留与可用性，确认后续成功读取和进程操作校验正常。
- [x] 3.3 在 `fixture_scan` 和 `thread_cpu_fixture` 中覆盖失效线程和并发读取。让进程和非主线程数量均达到 `PAR_THRESHOLD`，按 PID、TID 对比串行与 Rayon 结果，核对名称、CPU 字段、调度信息和身份。

## 4. 集成与性能验收

- [x] 4.1 在 macOS 和 Linux 运行 `cargo test --locked --workspace` 及 `cargo clippy --locked --workspace --all-targets -- -D warnings`，确认核心采样、批量导出与 TUI 集成检查通过。
- [x] 4.2 按第 1 组相同条件多次复测，汇总实际调用次数、分配次数和整轮耗时的中位数及范围。对照规格检查调用上限与缓冲复用，记录工作负载差异和任何耗时回退。

## 验收记录

macOS 和 Linux 的原生测试、调用次数、分配次数、两组交替基准及耗时波动已记录在[采样性能与验收记录](measurements.md)。
