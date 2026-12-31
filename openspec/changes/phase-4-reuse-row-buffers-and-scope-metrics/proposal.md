# Proposal

## Why

当前只有 TUI 首帧调用 `sample_into()`，内部仍会另建行数组，后台线程又从空采样器开始。Linux 只要显示 PSS、GPU 或延迟列，就会对整张进程表逐个读取，即使屏幕只容得下几十行。

## What Changes

- 让三个内置后端直接填充调用方的进程和线程行缓冲区。首帧与后台共享同一条采样历史，回收界面淘汰和后台覆盖的行缓冲区。
- 统一存活进程判定、历史匹配及指标有效性处理，复用缓存清理所需的存储，按平台保留 CPU 时间单位和分母。
- 按指标族分别决定跳过、仅采集可见进程或采集全表。按 PSS 排序时获取全部候选进程的 PSS，同时显示的 GPU 列只读取可见进程。
- 将排序、列、线程状态和可见进程列表作为一致的采样请求传递。对全表中相互独立的 `smaps_rollup`、`fdinfo` 读取使用有界并行，保留顺序读取路径。
- 用分配计数、读取次数、跨帧结果与输入延迟验证，覆盖滚动、PID 复用、权限失败和慢速渲染。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `sampling-pipeline` 明确跨帧行存储复用、首帧基线交接、快照所有权及共享指标推导的边界。
- `on-demand-metrics` 规定每类指标的采集范围、请求切换、部分失败和全表并行读取的结果。

## Impact

第四阶段接续 `phase-3-reduce-platform-sampling-cost`，沿用第二阶段的排序和缺失值规则。主要涉及 `crates/core/src/lib.rs`、`table.rs`、三个后端的 `system.rs`、TUI 的 `runtime.rs` 与 `app`，复用已有 Rayon、ArcSwap 和基准工具。第五阶段 `phase-5-optimize-rendering-and-batch-output` 可直接使用这些行缓冲区和采样接口。

两份既有主规格仍带有 `## ADDED Requirements` 标题。同步增量前需恢复主规格结构，并逐条核对已有五项需求。
