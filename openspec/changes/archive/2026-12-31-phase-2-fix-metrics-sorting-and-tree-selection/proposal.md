# Proposal

## Why

Linux 主机运行虚拟机时会重复计入访客 CPU 时间，处理器和调度策略列也可能一直显示默认值。线程重新显示、隐藏字段排序和进程树批量标记还会出现 CPU 突增、排序失真或漏选子进程，直接影响用户判断和操作目标。

## What Changes

- 校正 Linux 整机、单核和任务 CPU 的计算，读取进程与线程实际的 `PROCESSOR` 和 `SCHED_POLICY`。
- macOS、FreeBSD 恢复线程采集时重建线程 CPU 基线，区分预热期与实测空闲。
- 让 `STATE` 按状态字符排序。PSS 系列、GPU 和延迟指标的缺失值在升降序中均排在实测零之后。
- Linux 用户通过 F6 选择隐藏指标排序时，对所有参与排序的进程采集对应指标，切换排序或标签后重算需求。
- 修复同 PID 线程导致的 `c` 子树标记遗漏。重排和折叠后按行身份恢复选择，批量操作按进程实例去重并校验。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `linux-cpu-percent` 规定访客时间只计一次，明确线程基线失效时的输出语义。
- `process-metric-validity` 规定 Linux 调度字段来源、线程重采样的有效区间及可选指标的排序规则。
- `process-navigation` 规定状态排序、隐藏排序键的采集范围、子树标记及同 PID 线程的选择与操作目标。

## Impact

- 前序为第 1 阶段 `phase-1-restore-build-and-owner-visibility`。先恢复构建和所有者语义，再运行本阶段回归测试。
- 涉及 `gander-core` 的 Linux 解析、三平台采样、排序与树遍历，`gander-tui` 的采集设置、显示和选择，以及 `gander-bin` 复用的排序与导出测试。沿用现有配置键、快捷键、JSON 字段及依赖。
- 第 3 阶段 `phase-3-reduce-platform-sampling-cost` 将以本阶段测试为基准优化平台读取。第 4 阶段负责缓冲复用、视口采集和并行读取，第 5 阶段负责渲染与批量前 K 项选择。
