#!/usr/bin/env python3
"""Measure Respeek builds: startup time, idle CPU and memory.

    ./scripts/perf.py target/release/respeek [another/respeek ...]

Runs the real app on the current display. Give two builds to compare them: their runs alternate, so
that background load hits both alike. Each build gets its own settings, caches and message bus, which
leaves your settings and a Respeek you have open alone. The first start fills the caches and is not counted. Keep the window uncovered while it runs.
"""
import argparse, os, re, signal, statistics, subprocess, sys, tempfile, time
from pathlib import Path

BUS = """<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:tmpdir=/tmp</listen><policy context="default">
<allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"""
TICK = os.sysconf("SC_CLK_TCK")
STARTUP = re.compile(r"(interface loaded|live data on screen) after (\d+) ms")


def launch(binary, tmp, page, args=()):
    home = Path(tmp, re.sub(r"\W", "_", binary))
    for d in ("config/respeek", "data", "cache"):
        (home / d).mkdir(parents=True, exist_ok=True)
    (home / "config/respeek/settings.toml").write_text(
        f'first_time_running = false\nselected_page = "{page}"\nselected_device = "cpu"\n')
    env = dict(os.environ, XDG_CONFIG_HOME=str(home / "config"), XDG_DATA_HOME=str(home / "data"),
               XDG_CACHE_HOME=str(home / "cache"), RUST_LOG="error,respeek::startup=info")
    log = open(home / "log", "w+")
    p = subprocess.Popen(["dbus-run-session", f"--config-file={tmp}/bus.conf", "--", binary, *args],
                         env=env, stdout=log, stderr=log, start_new_session=True)
    return p, log


def tree(root):
    """pid -> command name for every descendant of `root`."""
    kids, names = {}, {}
    for d in Path("/proc").iterdir():
        if d.name.isdigit():
            try:
                stat = (d / "stat").read_text()
            except OSError:
                continue
            name, rest = stat[stat.index("(") + 1:stat.rindex(")")], stat[stat.rindex(")") + 2:].split()
            names[int(d.name)] = name
            kids.setdefault(int(rest[1]), []).append(int(d.name))
    out, stack = {}, [root]
    while stack:
        for k in kids.get(stack.pop(), []):
            out[k] = names[k]
            stack.append(k)
    return out


def part(name):
    if name.startswith("respeek-magpie"):
        return "magpie"
    if name.startswith("respeek"):
        return "shell"
    return "webkit" if name.startswith("WebKit") else None


def cpu_ticks(pid):
    f = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return int(f[11]) + int(f[12])


def pss_mb(pid):
    return int(re.search(r"^Pss:\s+(\d+)", Path(f"/proc/{pid}/smaps_rollup").read_text(), re.M)[1]) / 1024


def startup(binary, tmp):
    p, log = launch(binary, tmp, "performance", ["--smoke-test"])
    p.wait(timeout=60)
    log.seek(0)
    found = {k: int(v) for k, v in STARTUP.findall(log.read())}
    return found["interface loaded"], found["live data on screen"]


STEAL_FOCUS = """
import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gtk
w = Gtk.Window(title="has the focus", default_width=160, default_height=60, resizable=False)
w.show_all()
Gtk.main()
"""


def idle(binary, tmp, page, warmup, window, background=False):
    p, _ = launch(binary, tmp, page)
    other = None
    try:
        if background:
            time.sleep(2)
            other = subprocess.Popen([sys.executable, "-c", STEAL_FOCUS], stderr=subprocess.DEVNULL)
        time.sleep(warmup)
        procs = {pid: part(n) for pid, n in tree(p.pid).items() if part(n)}
        before, t0 = {pid: cpu_ticks(pid) for pid in procs}, time.monotonic()
        time.sleep(window)
        took = time.monotonic() - t0
        out = {}
        for pid, which in procs.items():
            out[f"cpu {which}"] = out.get(f"cpu {which}", 0) + (cpu_ticks(pid) - before[pid]) / TICK / took * 100
            out[f"mem {which}"] = out.get(f"mem {which}", 0) + pss_mb(pid)
        return out
    finally:
        if other:
            other.kill()
            other.wait()
        os.killpg(p.pid, signal.SIGTERM)
        p.wait()


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("builds", nargs="+")
    a.add_argument("--starts", type=int, default=8)
    a.add_argument("--idle-runs", type=int, default=1)
    a.add_argument("--warmup", type=float, default=5)
    a.add_argument("--window", type=float, default=12)
    a.add_argument("--pages", default="performance,apps")
    a.add_argument("--background", action="store_true", help="give another window the focus while idling")
    o = a.parse_args()
    builds = [str(Path(b).resolve()) for b in o.builds]
    rows = {}
    add = lambda name, b, v: rows.setdefault(name, {}).setdefault(b, []).append(v)
    with tempfile.TemporaryDirectory() as tmp:
        Path(tmp, "bus.conf").write_text(BUS)
        for i in range(o.starts + 1 if o.starts else 0):
            for b in builds:
                ui, data = startup(b, tmp)
                if i:
                    add("interface loaded, ms", b, ui)
                    add("live data on screen, ms", b, data)
        for _ in range(o.idle_runs):
            for page in filter(None, o.pages.split(",")):
                for b in builds:
                    for k, v in idle(b, tmp, page, o.warmup, o.window, o.background).items():
                        add(f"{page}: {k}, {'% of a core' if k.startswith('cpu') else 'MB'}", b, v)
    for i, b in enumerate(builds):
        print(f"{chr(65 + i)} = {b}")
    print(f"\n{'median (min to max)':<40}" + "".join(f"{chr(65 + i):>26}" for i in range(len(builds))))
    for name, by in rows.items():
        cells = [f"{statistics.median(by[b]):.1f} ({min(by[b]):.1f} to {max(by[b]):.1f})" if b in by else "-" for b in builds]
        print(f"{name:<40}" + "".join(f"{c:>26}" for c in cells))


if __name__ == "__main__":
    sys.exit(main())
