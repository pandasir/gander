# Proposal

## Why

树视图每次重绘都会为整棵树拼接并逐行查找前缀，筛选时还要反复复制命令行、统计全表。批处理连预热快照也会排序，只取前几行时仍搬运全部匹配行，进程和线程越多，额外开销越大。

## What Changes

- 让滚动、移动选中行和调整窗口复用当前视图的树前缀、当前快照的 CPU 与内存条形图最大值以及筛选计数。
- F3 搜索、F4 筛选和批处理过滤共用按字节匹配逻辑，消除逐行分配，保持各入口的查询语义。
- 批处理预热只建立采样历史。每次正式输出按索引借用同一快照的行，小 `--limit` 只对选中的前 K 行排序。
- 用固定字段直接序列化 JSON，保留文本格式、JSON 数组流、字段类型和缺失值语义。
- 在相同负载下对比树视图首尾、搜索筛选和批处理的耗时与分配次数，按现有 TUI 性能规格验收。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `tui-runtime-efficiency` — 约束同一视图重绘的重复计算与搜索、筛选的逐行分配。
- `batch-sampling` — 约束预热快照生命周期、有限输出的排序工作量及单快照流式输出的内存成本。

## Impact

本阶段依赖 `phase-2-fix-metrics-sorting-and-tree-selection` 的排序与树选择规则，以及 `phase-4-reuse-row-buffers-and-scope-metrics` 的采样缓冲复用。改动集中在 `gander-core` 的表格匹配和排序、`gander-tui` 的视图状态与绘制、`gander-bin` 的批处理与导出。沿用现有 CLI、配置、平台采样选项和 Serde 依赖。
