//! Reading `/proc` and `/sys`.
//!
//! Process and thread stat reads reuse per-worker path and input buffers.

use std::cell::RefCell;
use std::ffi::CStr;
use std::fs;
use std::io;
use std::os::fd::FromRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::linux::parse::GpuUsage;
use crate::row::Row;
use crate::table::{Cache, Stable};
use crate::Pid;

thread_local! {
    static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; 4096]);
    static PATH: RefCell<Vec<u8>> = RefCell::new(Vec::with_capacity(64));
}

/// Keep initialized storage across reads. Only bytes before `used` belong to
/// this file, and the caller gets a length only after a successful EOF.
fn read_into_buf(mut reader: impl io::Read, buf: &mut Vec<u8>) -> io::Result<usize> {
    let mut used = 0;
    let mut probe = [0];
    loop {
        // Probe for EOF before growing a buffer that fits the record exactly.
        let full = used == buf.len();
        let dest = if full {
            &mut probe[..]
        } else {
            &mut buf[used..]
        };
        match reader.read(dest) {
            Ok(0) => return Ok(used),
            Ok(n) => {
                if full {
                    buf.push(probe[0]);
                    buf.resize(buf.capacity(), 0);
                }
                used += n;
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Run `f` with the contents of `path`, using the shared scratch buffer.
fn with_file<R>(path: &[u8], f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    let file = fs::File::open(std::ffi::OsStr::from_bytes(path)).ok()?;
    BUF.with_borrow_mut(|buf| {
        let n = read_into_buf(file, buf).ok()?;
        Some(f(&buf[..n]))
    })
}

/// Build `"<root>/<pid>/<suffix>"` into the thread-local path buffer and run `f`
/// with the resulting path.
fn proc_path<R>(root: &Path, pid: Pid, suffix: &str, f: impl FnOnce(&mut Vec<u8>) -> R) -> R {
    PATH.with_borrow_mut(|p| {
        p.clear();
        p.extend_from_slice(root.as_os_str().as_bytes());
        if !p.is_empty() && !p.ends_with(b"/") {
            p.push(b'/');
        }
        write_pid(p, pid);
        if !suffix.is_empty() {
            p.push(b'/');
            p.extend_from_slice(suffix.as_bytes());
        }
        f(p)
    })
}

fn write_pid(out: &mut Vec<u8>, mut pid: Pid) {
    let mut tmp = [0u8; 10];
    let mut i = tmp.len();
    if pid == 0 {
        out.push(b'0');
        return;
    }
    while pid > 0 {
        i -= 1;
        tmp[i] = b'0' + (pid % 10) as u8;
        pid /= 10;
    }
    out.extend_from_slice(&tmp[i..]);
}

/// List process IDs by scanning `/proc` for numeric directory entries.
pub fn list_pids(root: &Path) -> io::Result<Vec<Pid>> {
    let mut out = Vec::with_capacity(512);
    for entry in fs::read_dir(root)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let bytes = name.as_bytes();
        if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Ok(pid) = name.to_string_lossy().parse::<Pid>() {
            out.push(pid);
        }
    }
    Ok(out)
}

/// List the thread ids inside a process (`/proc/<pid>/task`).
///
/// A process is its own thread group leader, so the leader's tid equals its pid
/// and appears in this list too; callers filter or keep it deliberately.
pub fn list_tids(root: &Path, pid: Pid) -> io::Result<Vec<Pid>> {
    let mut out = Vec::with_capacity(8);
    let dir = root.join(pid.to_string()).join("task");
    for entry in fs::read_dir(dir)? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let bytes = name.as_bytes();
        if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
            continue;
        }
        if let Ok(tid) = name.to_string_lossy().parse::<Pid>() {
            out.push(tid);
        }
    }
    Ok(out)
}

/// Read `stat` for one thread of `pid`.
///
/// `/proc/<pid>/task/<tid>/stat` is the same format as a process's `stat`, with
/// the thread's own CPU counters. The identity files (`status`, `cmdline`) are
/// per-process, so a thread row reuses its leader's.
pub fn read_thread_stat(
    root: &Path,
    pid: Pid,
    tid: Pid,
) -> Option<(crate::row::CommBuf, super::parse::StatFields)> {
    read_task_stat(root, pid, Some(tid)).ok()
}

/// Read the `stat` file of one process.
pub fn read_stat(root: &Path, pid: Pid) -> Option<(crate::row::CommBuf, super::parse::StatFields)> {
    read_stat_checked(root, pid).ok()
}

pub fn read_stat_checked(
    root: &Path,
    pid: Pid,
) -> io::Result<(crate::row::CommBuf, super::parse::StatFields)> {
    read_task_stat(root, pid, None)
}

fn read_task_stat(
    root: &Path,
    pid: Pid,
    tid: Option<Pid>,
) -> io::Result<(crate::row::CommBuf, super::parse::StatFields)> {
    let file = proc_path(root, pid, "", |path| {
        if let Some(tid) = tid {
            path.extend_from_slice(b"/task/");
            write_pid(path, tid);
        }
        path.extend_from_slice(b"/stat\0");
        let path = CStr::from_bytes_with_nul(path).map_err(|_| io::ErrorKind::InvalidInput)?;
        open_stat(path)
    })?;
    read_stat_from(file)
}

/// Pass the existing terminated path directly to open(2). File::open would
/// allocate another C string for long fixture or alternate proc roots.
fn open_stat(path: &CStr) -> io::Result<fs::File> {
    loop {
        // SAFETY: path is a live NUL-terminated C string. No mode argument is
        // needed because the flags never request file creation.
        let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC) };
        if fd >= 0 {
            // SAFETY: open returned a new descriptor. File takes sole ownership.
            return Ok(unsafe { fs::File::from_raw_fd(fd) });
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

fn read_stat_from(
    reader: impl io::Read,
) -> io::Result<(crate::row::CommBuf, super::parse::StatFields)> {
    BUF.with_borrow_mut(|buf| {
        let n = read_into_buf(reader, buf)?;
        super::parse::parse_stat(&buf[..n])
            .map(|(_, comm, fields)| (comm, fields))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid process stat"))
    })
}

/// Join a NUL-separated `cmdline` into a displayable single line.
fn join_argv(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len());
    let mut first = true;
    for part in b.split(|c| *c == 0) {
        if part.is_empty() {
            continue;
        }
        if !first {
            s.push(' ');
        }
        s.push_str(&String::from_utf8_lossy(part));
        first = false;
    }
    s
}

/// Apply `stat` fields to a row.
pub fn apply_stat(out: &mut Row, fields: &super::parse::StatFields, page_size: u64) {
    super::parse::fill_row(out, fields, page_size);
}

/// Fetch process metadata, reusing an unexpired cache entry when available.
pub fn read_identity(root: &Path, pid: Pid, starttime: u64, cache: &mut Cache) -> Stable {
    if let Some(hit) = cache.get(pid, starttime) {
        return hit.clone();
    }

    // Linux reserves all-ones as the invalid uid (-1). Keep it internal to
    // the cache and expose an unknown flag rather than fabricating root.
    let mut stable = Stable {
        uid: u32::MAX,
        ..Stable::default()
    };

    proc_path(root, pid, "status", |p| {
        if let Some(uid) = with_file(p, super::parse::parse_status_uid).flatten() {
            stable.uid = uid;
        }
    });

    let mut cmdline = None;
    proc_path(root, pid, "cmdline", |p| {
        cmdline = with_file(p, join_argv).filter(|s| !s.is_empty());
    });
    stable.cmdline = cmdline.map(Arc::from);

    let mut exe = None;
    let mut exe_deleted = false;
    proc_path(root, pid, "exe", |p| {
        if let Ok(target) = fs::read_link(std::ffi::OsStr::from_bytes(p)) {
            let text = target.to_string_lossy();
            // The kernel appends " (deleted)" to the link target once the file
            // backing a running process is unlinked or replaced. This is the only
            // available signal: an mtime comparison needs the path to still
            // exist, which is precisely what deleting it removes.
            exe_deleted = text.ends_with(" (deleted)");
            let path = text.strip_suffix(" (deleted)").unwrap_or(&text);
            exe = Some(Arc::from(path));
        }
    });
    stable.exe = exe;
    stable.exe_deleted = exe_deleted;

    // The working directory. A `readlink` like `exe`, and readable for the same
    // processes (the link is only resolvable by the owner or CAP_SYS_PTRACE), so a
    // failure is another user's process and yields `None`, which renders `-`.
    proc_path(root, pid, "cwd", |p| {
        if let Ok(target) = fs::read_link(std::ffi::OsStr::from_bytes(p)) {
            stable.cwd = Some(Arc::from(target.to_string_lossy().as_ref()));
        }
    });

    // Session id is not part of the identity cache on Linux: it arrives in field 4
    // of `stat`, which the scan already parses, so `fill_row` sets it. The `stable`
    // field exists for macOS, where `getsid` is a syscall of its own.

    let mut cgroup = None;
    #[cfg(target_os = "linux")]
    let mut container = None;
    #[cfg(target_os = "linux")]
    let mut container_runtime = None;
    proc_path(root, pid, "cgroup", |p| {
        if let Some(entries) = with_file(p, super::fsops::parse_cgroup) {
            // The path, not the raw line: `12:cpuset:/docker/abc` carries the
            // hierarchy id and controller list, which no column wants.
            cgroup = super::fsops::preferred_path(&entries).map(Arc::from);
            #[cfg(target_os = "linux")]
            if let Some(c) = super::fsops::container_from_cgroup(&entries) {
                container = Some(Arc::from(c.id));
                container_runtime = Some(Arc::from(c.runtime));
            }
        }
    });
    stable.cgroup = cgroup;

    // A container with its own cgroup namespace reports `/` in
    // `/proc/<pid>/cgroup`, so the path above says nothing. The PID namespace
    // still distinguishes a *child* container, and without this the difference
    // between "not containerised" and "containerised but unidentified" is lost.
    //
    // Only consulted when the path did not already identify a container: the path
    // is the *informative* signal (it names the runtime and the id), the namespace
    // is the *membership* signal, and the path wins when both exist.
    //
    // The id is left as `?` rather than filled with something we made up. A
    // namespace inode is not a container id, and printing one would look like an
    // identifier while telling the reader nothing they can act on.
    #[cfg(target_os = "linux")]
    if container.is_none()
        && matches!(
            super::fsops::in_different_pid_namespace(root, pid),
            Some(true)
        )
    {
        container = Some(Arc::from("?"));
        container_runtime = Some(Arc::from("container"));
    }

    #[cfg(target_os = "linux")]
    {
        stable.container = container;
        stable.container_runtime = container_runtime;
    }

    stable.is_kernel_thread = stable.cmdline.is_none() && stable.exe.is_none();

    cache.insert(pid, starttime, stable.clone());
    stable
}

/// Read `/proc/meminfo`.
pub fn read_meminfo(
    root: &Path,
    mem: &mut crate::system::MemInfo,
    swap: &mut crate::system::SwapInfo,
) {
    let mut path = PathBuf::from(root);
    path.push("meminfo");
    with_file(path.as_os_str().as_bytes(), |b| {
        super::parse::parse_meminfo(b, mem, swap)
    });
}

/// Read `/proc/stat`.
pub fn read_proc_stat(root: &Path) -> Vec<crate::system::CpuTimes> {
    let mut path = PathBuf::from(root);
    path.push("stat");
    with_file(path.as_os_str().as_bytes(), super::parse::parse_proc_stat).unwrap_or_default()
}

/// Read `/proc/loadavg`.
pub fn read_loadavg(root: &Path) -> Option<[f64; 3]> {
    let mut path = PathBuf::from(root);
    path.push("loadavg");
    with_file(path.as_os_str().as_bytes(), super::parse::parse_loadavg)
}

/// Read `/proc/uptime`, returning whole seconds.
pub fn read_uptime(root: &Path) -> Option<u64> {
    let mut path = PathBuf::from(root);
    path.push("uptime");
    with_file(path.as_os_str().as_bytes(), |b| {
        let s = String::from_utf8_lossy(b);
        let secs = s.split_whitespace().next()?;
        secs.split('.').next()?.parse::<u64>().ok()
    })
    .flatten()
}

/// Whether `/proc/<pid>` still refers to the same process identified by
/// `starttime`. Used to detect PID reuse between two samples.
pub fn is_same_process(root: &Path, pid: Pid, starttime: u64) -> bool {
    read_stat(root, pid)
        .map(|(_, fields)| fields.starttime == starttime)
        .unwrap_or(false)
}

/// Read host-wide network counters from `/proc/net/dev`.
///
/// Missing on a system with no networking at all; that is reported as zeroes
/// rather than as an error, because the meter should show `0 B/s`, not vanish.
pub fn read_net_counters(root: &Path) -> crate::system::NetCounters {
    let mut path = PathBuf::from(root);
    path.push("net");
    path.push("dev");
    with_file(path.as_os_str().as_bytes(), super::parse::parse_net_dev).unwrap_or_default()
}

/// Read host-wide disk counters from `/proc/diskstats`.
///
/// The authoritative "is this a whole disk" test is the presence of
/// `/sys/block/<name>`; it is consulted per device, because `/proc/diskstats`
/// mixes disks and partitions in one file. When `/sys` is not readable (a
/// fixture tree, a container) the name heuristic is used instead.
pub fn read_disk_counters(root: &Path) -> crate::system::DiskCounters {
    // `root` is `/proc`; sysfs lives beside it at `/sys` for the live tree. A
    // fixture root has neither, and the heuristic covers that case.
    let sys_block = root
        .parent()
        .map(|p| p.join("sys/block"))
        .filter(|p| p.is_dir());

    let mut path = PathBuf::from(root);
    path.push("diskstats");
    with_file(path.as_os_str().as_bytes(), |b| {
        super::parse::parse_diskstats(b, |name| match &sys_block {
            Some(dir) => dir.join(std::ffi::OsStr::from_bytes(name)).is_dir(),
            None => super::parse::looks_like_whole_disk(name),
        })
    })
    .unwrap_or_default()
}

/// Read `/proc/pressure/{cpu,memory,io,irq}`.
///
/// Returns `None` when none of them exist. PSI arrived in Linux 4.20 and is only
/// present when `CONFIG_PSI=y`; on older kernels or a `psi=0` boot parameter the
/// files are absent, and a meter that drew four empty bars would look like an
/// idle machine rather than an unavailable feature.
///
/// The four files are read individually: a kernel can expose `cpu` and `memory`
/// but not `irq` (the per-resource files are gated on the kernel's own feature
/// detection), so one missing file must not discard the other three.
pub fn read_psi(root: &Path) -> Option<crate::system::Psi> {
    let mut psi = crate::system::Psi::default();
    let read = |name: &str| -> Option<crate::system::PsiResource> {
        let path = root.join("pressure").join(name);
        with_file(path.as_os_str().as_bytes(), super::parse::parse_psi)
    };

    if let Some(r) = read("cpu") {
        psi.cpu = r;
    }
    if let Some(r) = read("memory") {
        psi.memory = r;
    }
    if let Some(r) = read("io") {
        psi.io = r;
    }
    if let Some(r) = read("irq") {
        psi.irq = r;
    }

    if psi.any_present() {
        Some(psi)
    } else {
        None
    }
}

/// Read every zram device's `/sys/block/zram<N>/mm_stat`.
///
/// `root` here is `/proc`, and sysfs lives beside it at `/sys`. A fixture tree or
/// a container with a masked `/sys` simply reports no devices.
pub fn read_zram(root: &Path) -> crate::system::ZramInfo {
    let mut out = crate::system::ZramInfo::default();
    let Some(sys) = root.parent().map(|p| p.join("sys/block")) else {
        return out;
    };
    let Ok(entries) = fs::read_dir(&sys) else {
        return out;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_bytes = name.as_bytes();
        // `zram0`, `zram1`, … — a device, not some other entry that happens to
        // start with the same letters.
        if !name_bytes.starts_with(b"zram")
            || !name_bytes[b"zram".len()..].iter().all(u8::is_ascii_digit)
            || name_bytes.len() == b"zram".len()
        {
            continue;
        }
        let Ok(name_str) = std::str::from_utf8(name_bytes) else {
            continue;
        };
        let mm_stat = sys.join(&name).join("mm_stat");
        if let Some(device) = with_file(mm_stat.as_os_str().as_bytes(), |b| {
            super::parse::parse_zram_mm_stat(b, name_str)
        })
        .flatten()
        {
            out.devices.push(device);
        }
    }

    out.devices.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Read `/proc/<pid>/fdinfo/*` and sum every DRM descriptor's counters.
///
/// # Cost
///
/// One `readdir` plus one open/read per file descriptor. On a desktop this is a
/// few thousand small reads per sample, which is why it is gated behind
/// `ScanOptions::gpu` — the same treatment `smaps_rollup` gets. A process with no
/// descriptors (kernel threads have no `fd` directory at all) costs one failed
/// `readdir`.
///
/// `None` means "no GPU work visible": either the process holds no DRM fd, or the
/// files are unreadable because it belongs to another user.
pub fn read_gpu_usage(proc_root: &Path, pid: crate::Pid) -> Option<GpuUsage> {
    let fdinfo = proc_root.join(pid.to_string()).join("fdinfo");
    let entries = fs::read_dir(fdinfo).ok()?;

    let mut total: Option<GpuUsage> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Some(usage) = super::parse::parse_fdinfo_drm(&bytes) else {
            continue;
        };
        let acc = total.get_or_insert_with(GpuUsage::default);
        acc.gpu_ns = acc.gpu_ns.saturating_add(usage.gpu_ns);
        acc.busy_ns = acc.busy_ns.saturating_add(usage.busy_ns);
        acc.mem_ns = acc.mem_ns.saturating_add(usage.mem_ns);
    }
    total
}

/// Read `max_pool_percent` from `/sys/module/zswap/parameters`.
///
/// Used to give the zswap meter a ceiling. Returns `None` when zswap is not
/// loaded or the parameter is unreadable, in which case the meter scales against
/// the largest value it has seen instead.
pub fn read_zswap_max_percent(root: &Path) -> Option<u64> {
    let sys = root.parent()?.join("sys/module/zswap/parameters");
    with_file(sys.join("max_pool_percent").as_os_str().as_bytes(), |b| {
        let text = String::from_utf8_lossy(b);
        text.trim().parse::<u64>().ok()
    })
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_writing() {
        for pid in [0u32, 1, 9, 10, 42, 1234, 4_194_304] {
            let mut v = Vec::new();
            write_pid(&mut v, pid);
            assert_eq!(String::from_utf8(v).unwrap(), pid.to_string());
        }
    }

    #[test]
    fn pid_path_shape() {
        let mut seen = String::new();
        proc_path(Path::new("/proc"), 42, "stat", |b| {
            seen = String::from_utf8_lossy(b).into_owned();
        });
        assert_eq!(seen, "/proc/42/stat");

        let mut root_only = String::new();
        proc_path(Path::new("/proc"), 1, "", |b| {
            root_only = String::from_utf8_lossy(b).into_owned();
        });
        assert_eq!(root_only, "/proc/1");

        let root = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff/"));
        proc_path(root, 42, "stat", |path| {
            assert_eq!(path.as_slice(), b"/tmp/\xff/42/stat");
        });
    }

    #[test]
    fn stat_buffer_grows_only_when_the_record_exceeds_capacity() {
        let mut buf = vec![0; 4];
        let initial = buf.capacity();
        assert_eq!(read_into_buf(&b"1234"[..], &mut buf).unwrap(), 4);
        assert_eq!(buf.capacity(), initial);
        assert_eq!(read_into_buf(&b"abcde"[..], &mut buf).unwrap(), 5);
        assert_eq!(&buf[..5], b"abcde");
        let grown = buf.capacity();
        assert!(grown > initial);
        for bytes in [&b"x"[..], &b"short"[..], &b""[..]] {
            let n = read_into_buf(bytes, &mut buf).unwrap();
            assert_eq!(&buf[..n], bytes);
            assert_eq!(buf.capacity(), grown);
        }
    }

    #[test]
    fn stat_errors_discard_partial_and_previous_records() {
        use std::io::Read;

        struct Failure(io::ErrorKind);
        impl Read for Failure {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(self.0.into())
            }
        }

        let valid = &include_bytes!("../../tests/fixtures/proc/42/stat")[..];
        let expected = read_stat_from(valid).unwrap();
        // Even a parseable prefix must be discarded if the next read fails.
        for kind in [
            io::ErrorKind::PermissionDenied,
            io::ErrorKind::UnexpectedEof,
        ] {
            let error = read_stat_from(valid.chain(Failure(kind))).unwrap_err();
            assert_eq!(error.kind(), kind);
            let invalid = read_stat_from(&b"42 "[..]).unwrap_err();
            assert_eq!(invalid.kind(), io::ErrorKind::InvalidData);
            assert_eq!(read_stat_from(valid).unwrap(), expected);
        }
    }

    #[test]
    fn stat_path_rejects_embedded_nul() {
        let root = Path::new("/proc\0/other");
        assert_eq!(
            read_stat_checked(root, 42).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(read_thread_stat(root, 42, 43).is_none());
    }

    #[test]
    fn argv_joining() {
        assert_eq!(join_argv(b"/bin/sh\0-c\0echo hi\0"), "/bin/sh -c echo hi");
        assert_eq!(join_argv(b""), "");
        assert_eq!(join_argv(b"\0\0"), "");
    }

    #[test]
    fn fixture_scan() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/proc"));
        if !root.exists() {
            return; // fixtures are added in a later step
        }
        let pids = list_pids(root).expect("readable fixture root");
        assert!(!pids.is_empty());
    }
}
