# Proposal

## Why

macOS 每轮为同一进程重复查询任务和会话信息，Linux 每读一份进程或线程的 `stat` 都会重新分配路径和文件缓冲。进程多或刷新频繁时，这些开销随采样量增长，适合在第 2 阶段校准指标后单独测量和消除。

## What Changes

- macOS 优先使用 `PROC_PIDTASKALLINFO` 返回的任务数据，读取失败时才调用 `PROC_PIDTASKINFO`。任务计数、原生优先级和指标可用性遵循现有规则。
- 每轮复用进程已取得的会话、终端和身份信息，让线程从所属进程继承这些字段。缓存刷新和线程枚举也遵守同一查询次数上限。
- Linux 让进程和线程的 `stat` 读取复用各工作线程的路径及字节缓冲，保留进程退出、权限不足、解析失败等情况的处理方式。
- 用回归测试、实际系统接口调用次数、缓冲分配次数和完整采样耗时验证收益。

## Capabilities

### New Capabilities

- `platform-sampling-efficiency` 约束单轮平台采样中的重复查询和逐条临时分配，并定义读取失败时的回退行为。

### Modified Capabilities

## Impact

涉及 `gander-core` 的 `darwin/{scan,system}.rs`、`linux/{scan,system}.rs`、相关测试及基准，覆盖 TUI 和批量输出共用的采样入口。同步更新 `docs/PORTABILITY.md` 中 macOS 任务计数的数据来源。

前序为 `phase-2-fix-metrics-sorting-and-tree-selection`，本阶段沿用其字段解析和 CPU 计算。共享缓存、跨帧行缓冲和昂贵指标采集范围由 `phase-4-reuse-row-buffers-and-scope-metrics` 负责。
