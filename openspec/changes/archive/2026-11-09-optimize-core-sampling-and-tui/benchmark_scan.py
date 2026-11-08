#!/usr/bin/env python3
"""Compare live batch sampling with and without thread enumeration."""
import json
import os
import resource
import subprocess
import sys
import tempfile
import time

binary = os.path.abspath(sys.argv[1])
with tempfile.TemporaryDirectory(prefix="gander-bench-") as directory:
    env = dict(os.environ, GANDER_CONFIG=os.path.join(directory, "config.toml"),
               XDG_STATE_HOME=directory)
    rows = json.loads(subprocess.check_output([binary, "--json", "--threads"], env=env))
    print(f"processes={sum(not r['is_thread'] for r in rows)} threads={sum(r['is_thread'] for r in rows)}")
    for threads in (False, True):
        args = [binary, "--json", "--limit", "1", "-n", "10", "-d", "100"]
        if threads:
            args.append("--threads")
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        start = time.monotonic()
        subprocess.run(args, env=env, stdout=subprocess.DEVNULL, check=True)
        elapsed = time.monotonic() - start
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        cpu = after.ru_utime + after.ru_stime - before.ru_utime - before.ru_stime
        print(f"threads={threads} samples=10 delay_ms=100 wall_seconds={elapsed:.4f} cpu_seconds={cpu:.4f}")
