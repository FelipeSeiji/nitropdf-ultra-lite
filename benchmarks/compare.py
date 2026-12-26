# SPDX-License-Identifier: AGPL-3.0-or-later
import os
import statistics
import subprocess as sp
import sys
import time

old, new = sys.argv[1:]
apps = [new, old]

def finish(process):
    _, status, usage = os.wait4(process.pid, 0)
    process.returncode = os.waitstatus_to_exitcode(status)
    assert process.returncode == 0
    return round((usage.ru_utime + usage.ru_stime) * 1000, 1), usage.ru_maxrss

def keys(*args):
    sp.run(["./keys", *args], check=True, stdout=sp.DEVNULL)

for app in apps:
    process = sp.Popen([app, "many.pdf"])
    keys("?1 / 300")
    for repeat in range(3):
        start = time.monotonic()
        keys("?1 / 300", "slash", "?1 de 300")
        print("search", app, repeat + 1, round((time.monotonic() - start) * 1000))
        keys("?1 / 300", "Escape", "@100")
    keys("?1 / 300", "q")
    print("search CPU/RSS", finish(process))

scroll = ["v", "@100"] + ["Down", "@95"] * 8
cases = [
    ("start", ["Down", "@32"] * 8 + ["End", "?2 / 2"], 9),
    ("inside", scroll + ["Up", "@95", "Down", "@95"] * 4, 5),
    ("cross", scroll + ["Down", "@95", "Up", "@95"] * 4, 5),
]
for label, steps, repeats in cases:
    results = {app: [] for app in apps}
    for rep in range(repeats):
        for app in apps[::1 if rep % 2 == 0 else -1]:
            start = time.monotonic()
            process = sp.Popen([app, "demo.pdf"])
            driver = sp.Popen(["./keys", "?1 / 2", *steps, "q"], stdout=sp.PIPE)
            assert driver.stdout.readline()
            elapsed = round((time.monotonic() - start) * 1000, 1)
            assert driver.wait() == 0
            results[app].append([elapsed, *finish(process)])
    for app, rows in results.items():
        print(label, app, [statistics.median(v) for v in zip(*rows)], rows)
