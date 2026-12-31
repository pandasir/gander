# Tasks

## 1. 恢复跨平台构建

- [x] 1.1 在 `crates/core/src/row` 恢复 `RowFlags::UNKNOWN_UID` 和 `Row::uid_known()`，清理拆分后多余的导入。用已知 UID 0、未知 UID 和普通 UID 三种行验证标志及其他位互不干扰。
- [x] 1.2 补齐 Linux 命名空间兜底及 FreeBSD 的 `cmdline`、`exe`、`cwd` 类型转换，以 `cargo check --locked -p gander-core --target x86_64-unknown-linux-gnu --target x86_64-unknown-freebsd --target aarch64-apple-darwin` 检查三个后端。
- [x] 1.3 对照 `d386630` 核对拆分后对外路径和模块可见性，例如 `row::DEFAULT_COLUMNS` 和 `app::render_field`。恢复遗漏的公开导出并用跨模块导入检查和 `cargo check --locked --workspace --all-targets` 验证。

## 2. 统一所有者状态

- [x] 2.1 让 Linux 正常采样和 `stat` 错误回退统一写入所有者状态。在 `thread_cpu_fixture.rs` 增加损坏的 `stat` 搭配有效、缺失和无效 `status` 的用例，验证资源错误与 UID 可用性独立，已退出进程仍被跳过。
- [x] 2.2 验证进程与线程继承相同的 UID 及已知标志。扩展现有缓存刷新和 PID 复用测试，覆盖未知到已知和已知到未知的切换，运行 `cargo test --locked -p gander-core`。
- [x] 2.3 恢复 USER 列、详情面板和用户过滤计数的可用性判断，恢复 `unknown_owner_is_not_displayed_or_filtered_as_root`。用两种布局验证未知占位、仅一条真实 root 匹配及全未知时只有 All users，运行 `cargo test --locked -p gander-tui`。
- [x] 2.4 在 `crates/bin/src/export.rs` 的序列化测试中并列真实 UID 0 和未知 UID，验证两个数字均为 0、`uid_known` 分别为 true 和 false，运行 `cargo test --locked -p gander-bin`。

## 3. 集成验收

- [x] 3.1 按仓库 CI 对本阶段涉及的 Rust 文件检查格式，运行 `cargo test --locked --workspace` 和 `cargo clippy --locked --workspace --all-targets -- -D warnings`，核对测试已实际执行。
- [x] 3.2 对 Linux x86_64、macOS ARM64 和 FreeBSD x86_64 分别执行 `cargo check --locked --workspace --all-targets --target <target>`，汇总本地和 CI 原生测试结果，标明仅完成交叉编译的目标。

## 验收记录

- macOS ARM64 原生工作区测试通过 497 项，失败 0 项，忽略 1 个用于启动子进程的辅助用例。改动文件的 rustfmt 检查和工作区 Clippy 严格检查均通过。
- Linux x86_64、macOS ARM64、FreeBSD x86_64 均通过工作区全部目标的 `cargo check`。Linux 和 FreeBSD 仅完成交叉编译检查。Linux 的模拟 `/proc` 测试在 macOS 运行。
- 远端已有的 Linux、macOS、FreeBSD 作业在修复前的 `54f90bc` 提交上失败。本地修复的原生 CI 结果待后续提交触发。[基线 CI](https://github.com/pandasir/gander/actions/runs/47671216643)
