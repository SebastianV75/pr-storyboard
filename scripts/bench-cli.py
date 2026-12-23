#!/usr/bin/env python3
"""Times every command agents use, in throwaway inboxes:
  scripts/bench-cli.py OUT.json RUNS BINARY [OTHER...]

Takes about a minute. Needs Linux and a Chromium-based browser (TWOUP_BROWSER names another one).
With two builds every sample runs both, one after the other, so whatever else the machine is doing slows both.
Don't measure while something is compiling."""
import json
import os
import pathlib
import random
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import time


def die(msg):
    print(f"bench-cli.py: {msg}", file=sys.stderr)
    sys.exit(2)


def parse_args():
    if any(a in ("-h", "--help") for a in sys.argv[1:]):
        print(__doc__)
        sys.exit(0)
    if sys.platform != "linux":
        die("Linux is required (reads /proc/<pid>/status)")
    if len(sys.argv) < 4:
        die("usage: scripts/bench-cli.py OUT.json RUNS BINARY [OTHER...]")
    out = pathlib.Path(sys.argv[1])
    if out.parent != pathlib.Path("") and not out.parent.is_dir():
        die(f"output directory does not exist: {out.parent}")
    try:
        runs = int(sys.argv[2])
    except ValueError:
        die(f"RUNS must be an integer, not {sys.argv[2]!r}")
    if runs < 1:
        die("RUNS must be at least 1")
    bins = [os.path.abspath(b) for b in sys.argv[3:]]
    for b in bins:
        if not (os.path.isfile(b) and os.access(b, os.X_OK)):
            die(f"binary is missing or not executable: {b}")
    return out, runs, bins


def reap(procs):
    for p in procs:
        if p.poll() is None:
            p.terminate()
    deadline = time.monotonic() + 2.0
    for p in procs:
        if p.poll() is None:
            try:
                p.wait(timeout=max(0.0, deadline - time.monotonic()))
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()


def make_fixtures(here, browser):
    """Real captures of the same page, taken by Chromium: small, large, and large with a noisy photo in it."""
    words = " ".join(
        random.Random(2).choice("invoice client total paid due late order cart".split())
        for _ in range(900)
    )
    noise = (
        "<canvas id=c width=700 height=450></canvas><script>"
        "let x=c.getContext('2d'),d=x.createImageData(700,450),s=1;"
        "for(let i=0;i<d.data.length;i++){s=s*48271%2147483647;"
        "d.data[i]=i%4==3?255:90+(i/2800|0)/4+s%24}"
        "x.putImageData(d,0,0)</script>"
    )

    def page(name, button, photo):
        f = here / f"{name}.html"
        f.write_text(
            f"<!doctype html><meta charset=utf-8><body style='font:14px sans-serif'>"
            f"<h1>Cart</h1><button style='padding:20px'>{button}</button>"
            f"{noise if photo else ''}<p>{words}"
        )
        return f

    for name, size, scale, photo in (("small", "640,400", 1, 0), ("large", "1440,900", 2, 0), ("photo", "1440,900", 2, 1)):
        for side, button in (("a", "Pay"), ("b", "Pay $40.00")):
            f = page(f"{name}-{side}", button, photo)
            subprocess.run(
                [
                    browser,
                    "--headless",
                    "--no-first-run",
                    "--disable-extensions",
                    "--hide-scrollbars",
                    f"--window-size={size}",
                    f"--force-device-scale-factor={scale}",
                    f"--user-data-dir={here}/profile",
                    f"--screenshot={f.with_suffix('.png')}",
                    f.as_uri(),
                ],
                check=True,
                capture_output=True,
                timeout=30,
            )


def main():
    out, runs, bins = parse_args()
    browser = os.environ.get("TWOUP_BROWSER") or "chromium"
    bench_dir = os.environ.get("BENCH_DIR") or None
    here = pathlib.Path(tempfile.mkdtemp(prefix="twoup-bench-", dir=bench_dir))

    def on_term(_signum, _frame):
        raise SystemExit(143)

    signal.signal(signal.SIGTERM, on_term)
    try:
        run_benchmarks(out, runs, bins, browser, here)
    finally:
        shutil.rmtree(here, ignore_errors=True)


def run_benchmarks(out, runs, bins, browser, here):
    make_fixtures(here, browser)

    def env(root):
        return {**os.environ, "TWOUP_DIR": str(root), "TWOUP_GH": "off"}

    def run(binary, root, *args, ok=(0,)):
        t = time.perf_counter()
        p = subprocess.run([binary, *args], env=env(root), capture_output=True, text=True, cwd=here)
        dt = (time.perf_counter() - t) * 1000
        assert p.returncode in ok, (args, p.returncode, p.stdout, p.stderr)
        return dt

    def new():
        return pathlib.Path(tempfile.mkdtemp(prefix="twoup-bench-", dir=here))

    def decide(d, rev, verdict, **extra):
        tmp = d / ".d.tmp"
        tmp.write_text(json.dumps(dict(revision=rev, verdict=verdict, requests=[] if verdict == "approved" else ["Fix it"], **extra)))
        os.rename(tmp, d / "decision.json")

    def story(root, repo, pr, decided=None, rev=1):
        d = root / f"{repo.replace('/', '_')}-{pr}"
        d.mkdir(parents=True, exist_ok=True)
        (d / "story.json").write_text(
            json.dumps(
                dict(
                    repo=repo,
                    pr=pr,
                    title="T",
                    ask="A",
                    agent="G",
                    revision=rev,
                    added=1,
                    before=None,
                    after=None,
                    metrics=[dict(name="Load", before=2, after=1, unit="ms")],
                )
            )
        )
        if decided:
            decide(d, rev, decided)
        return d

    results = {}

    def rec(name, by, unit="ms"):
        results[name] = [
            dict(median=statistics.median(v), min=min(v), max=max(v), n=len(v), unit=unit)
            for v in by
        ]
        print(
            f"{name:50}",
            *(f"{r['median']:8.2f} [{r['min']:.2f}-{r['max']:.2f}]" for r in results[name]),
            unit,
            f"n={results[name][0]['n']}",
            flush=True,
        )

    def many(name, fn, n=runs, unit="ms"):
        """One warmup, then n samples of each build, taking turns to go first."""
        by = [[] for _ in bins]
        for i in range(-1, n):
            for j in range(len(bins)):
                idx = (i + j) % len(bins)
                v = fn(bins[idx])
                if i >= 0:
                    by[idx].append(v)
        rec(name, by, unit)

    one = new()
    story(one, "acme/shop", 7)
    big = new()
    for i in range(1000):
        story(big, f"acme/r{i % 20}", i + 1, "approved" if i % 2 else None)
    asked = new()
    for i in range(1000):
        d = asked / f"acme_r{i % 20}-{i + 1}"
        d.mkdir()
        decide(d, 0, "changes", repo=f"acme/r{i % 20}")
    empty = new()

    for cmd in ("version", "help", "guide"):
        many(cmd, lambda b, c=cmd: run(b, empty, c))

    base = ["add", "--repo", "acme/shop", "--title", "T", "--agent", "G"]
    counter = [0]

    def add(binary, root, *args):
        counter[0] += 1
        return run(binary, root, *base, "--ask", f"A{counter[0]}", "--pr", str(counter[0] % 5 + 1), *args)

    work = new()
    many("add, metric only", lambda b: add(b, work, "--metric", "Load,2,1,ms"))
    many("add, metric only, 1000 PRs in inbox", lambda b: add(b, big, "--metric", "Load,2,1,ms"))
    for size in ("small", "large", "photo"):
        many(
            f"add, two {size} PNGs",
            lambda b, s=size: add(b, work, "--before", str(here / f"{s}-a.png"), "--after", str(here / f"{s}-b.png")),
        )
    many(
        "add, two HTML pages",
        lambda b: add(b, work, "--before", str(here / "large-a.html"), "--after", str(here / "large-b.html")),
        max(5, runs // 3),
    )
    many("reply, empty inbox (exit 1)", lambda b: run(b, empty, "reply", "--repo", "acme/shop", "--pr", "7", ok=(1,)))
    many("reply, waiting", lambda b: run(b, one, "reply", "--repo", "acme/shop", "--pr", "7", ok=(2,)))
    many("reply, decided, 1000 PRs in inbox", lambda b: run(b, big, "reply", "--repo", "acme/r1", "--pr", "2"))
    many("reply, short name, 1000 requests without evidence", lambda b: run(b, asked, "reply", "--repo", "r1", "--pr", "2"))

    rev = [1]

    def lag(binary):
        rev[0] += 1
        d = story(one, "acme/shop", 7, rev=rev[0])
        p = subprocess.Popen(
            [binary, "reply", "--repo", "acme/shop", "--pr", "7", "--wait", "20"],
            env=env(one),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            cwd=here,
        )
        try:
            time.sleep(0.25 + random.random() * 0.4)
            t = time.perf_counter()
            decide(d, rev[0], "approved")
            stdout, stderr = p.communicate(timeout=25)
            dt = (time.perf_counter() - t) * 1000
        finally:
            reap([p])
        assert p.returncode == 0, (p.returncode, stdout, stderr)
        return dt

    many("reply --wait, decision to answer", lag)

    story(one, "acme/shop", 8)
    # Five of each at once, each counted on its own.
    ps = []
    try:
        for _ in range(5):
            row = [
                subprocess.Popen(
                    [b, "reply", "--repo", "acme/shop", "--pr", "8", "--wait", "10"],
                    env=env(one),
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.PIPE,
                    text=True,
                    cwd=here,
                )
                for b in bins
            ]
            ps.append(row)
        time.sleep(5)
        peak = []
        for by in zip(*ps):
            vals = []
            for p in by:
                if p.poll() is not None:
                    raise RuntimeError(f"reply --wait exited early with code {p.returncode}: {p.stderr.read()}")
                with open(f"/proc/{p.pid}/status") as f:
                    line = next((l for l in f if l.startswith("VmHWM")), None)
                if line is None:
                    raise RuntimeError(f"VmHWM missing from /proc/{p.pid}/status")
                vals.append(int(line.split()[1]) / 1024)
            peak.append(vals)
        use = []
        for by in zip(*ps):
            vals = []
            for p in by:
                _, status, rusage = os.wait4(p.pid, 0)
                code = os.waitstatus_to_exitcode(status)
                p.returncode = code
                stderr = p.stderr.read()
                p.stderr.close()
                assert code == 2, (code, stderr)
                vals.append(rusage)
            use.append(vals)
    finally:
        reap([p for row in ps for p in row])
        for row in ps:
            for p in row:
                if p.stderr and not p.stderr.closed:
                    p.stderr.close()

    rec("reply --wait, CPU in 10 s", [[(u.ru_utime + u.ru_stime) * 1000 for u in by] for by in use])
    rec("reply --wait, wakeups in 10 s", [[u.ru_nvcsw for u in by] for by in use], "")
    rec("reply --wait, peak memory", peak, "MiB")
    with open(out, "w") as f:
        json.dump(results, f, indent=1)


if __name__ == "__main__":
    main()
