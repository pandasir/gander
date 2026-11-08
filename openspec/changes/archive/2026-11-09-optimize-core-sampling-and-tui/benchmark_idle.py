#!/usr/bin/env python3
"""Measure a six-second TUI session in a pseudo-terminal (macOS/Linux)."""
import fcntl
import json
import os
import select
import signal
import struct
import subprocess
import sys
import tempfile
import termios
import time

binary = os.path.abspath(sys.argv[1])
with tempfile.TemporaryDirectory(prefix="gander-bench-") as directory:
    env = dict(os.environ, GANDER_CONFIG=os.path.join(directory, "config.toml"),
               XDG_STATE_HOME=directory, TERM="xterm-256color")
    rows = json.loads(subprocess.check_output([binary, "--json", "--threads"], env=env))
    print(f"processes={sum(not r['is_thread'] for r in rows)} threads={sum(r['is_thread'] for r in rows)} delay_ms=1500")
    pid, master = os.forkpty()
    if pid == 0:
        os.execve(binary, [binary, "-d", "1500"], env)
    fcntl.ioctl(master, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))
    deadline = time.monotonic() + 6
    emitted = 0
    tail = b""
    while time.monotonic() < deadline:
        ready, _, _ = select.select([master], [], [], 0.1)
        if ready:
            try:
                chunk = os.read(master, 65536)
                emitted += len(chunk)
                tail = (tail + chunk)[-8192:]
            except OSError:
                break
    os.write(master, b"q")
    stop_deadline = time.monotonic() + 4
    while True:
        finished, status, usage = os.wait4(pid, os.WNOHANG)
        if finished:
            break
        if time.monotonic() >= stop_deadline:
            os.kill(pid, signal.SIGKILL)
            _, status, usage = os.wait4(pid, 0)
            break
        ready, _, _ = select.select([master], [], [], 0.1)
        if ready:
            try:
                chunk = os.read(master, 65536)
                emitted += len(chunk)
                tail = (tail + chunk)[-8192:]
            except OSError:
                pass
    os.close(master)
    print(f"seconds=6 cpu_seconds={usage.ru_utime + usage.ru_stime:.4f} output_bytes={emitted} exit={os.waitstatus_to_exitcode(status)}")
    if os.waitstatus_to_exitcode(status) != 0:
        print(tail.decode(errors="replace")[-2500:])
