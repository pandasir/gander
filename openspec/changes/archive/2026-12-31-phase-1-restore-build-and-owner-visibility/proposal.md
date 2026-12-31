# Proposal

## Why

提交 `54f90bc` 拆分进程行模型时遗漏了 UID 状态接口，Linux 与 FreeBSD 也有部分字符串仍按旧类型构造，三个目标都在编译 `gander-core` 时失败。界面同时丢失了未知用户判断，直接查找占位 UID 0 会把未知所有者显示为 root。

## What Changes

- 恢复 `RowFlags::UNKNOWN_UID` 和 `Row::uid_known()`，补齐 Linux 容器标识及 FreeBSD 命令行、可执行路径、工作目录的 `Arc<str>` 转换，清理拆分带来的导入和可见性问题。
- 统一处理 Linux 正常扫描、`stat` 错误回退和线程继承中的 UID 读取结果，区分真实 UID 0、其他已知 UID 和未知所有者。
- 让 USER 列、详情面板、用户选择器、过滤计数和 JSON 使用同一所有者状态。保留数字 `uid` 字段，通过 `uid_known` 表达可信度。
- 恢复在重构中丢失的未知所有者回归测试，并增加真实 root 与读取失败同时出现的案例。

## Capabilities

### New Capabilities

无。

### Modified Capabilities

- `process-metadata-freshness` 明确部分读取失败、线程继承与权限恢复时所有者状态在各输出端的表现。

## Impact

这是五阶段中的第一阶段，为 `phase-2-fix-metrics-sorting-and-tree-selection` 提供可构建、可测试的基线。涉及 `crates/core` 的进程行、Linux 与 FreeBSD 后端，`crates/tui/src/app` 的用户显示与筛选，以及 `crates/bin` 的 JSON 契约测试。验收覆盖 macOS、Linux、FreeBSD 的编译检查和现有 CI 平台测试。
