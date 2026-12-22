#!/usr/bin/env python3
"""Times every command agents use, in throwaway inboxes: scripts/bench-cli.py OUT.json RUNS BINARY [OTHER]

Takes about a minute. Needs Linux and a Chromium-based browser (TWOUP_BROWSER names another one).
With two builds every sample runs both, one after the other, so whatever else the machine is doing slows both.
Don't measure while something is compiling."""
import atexit, json, os, random, shutil, statistics, subprocess, sys, tempfile, time, pathlib
OUT, N, BINS = sys.argv[1], int(sys.argv[2]), [os.path.abspath(b) for b in sys.argv[3:]]
BROWSER = os.environ.get("TWOUP_BROWSER", "chromium")
HERE = pathlib.Path(tempfile.mkdtemp(prefix="twoup-bench-", dir=os.environ.get("BENCH_DIR")))
atexit.register(shutil.rmtree, HERE, True)
def fixtures():
    """Real captures of the same page, taken by Chromium: small, large, and large with a noisy photo in it."""
    words = " ".join(random.Random(2).choice("invoice client total paid due late order cart".split()) for _ in range(900))
    noise = "<canvas id=c width=700 height=450></canvas><script>let x=c.getContext('2d'),d=x.createImageData(700,450),s=1;for(let i=0;i<d.data.length;i++){s=s*48271%2147483647;d.data[i]=i%4==3?255:90+(i/2800|0)/4+s%24}x.putImageData(d,0,0)</script>"
    def page(name, button, photo):
        f = HERE / f"{name}.html"
        f.write_text(f"<!doctype html><meta charset=utf-8><body style='font:14px sans-serif'><h1>Cart</h1><button style='padding:20px'>{button}</button>{noise if photo else ''}<p>{words}")
        return f
    for name, size, scale, photo in (("small", "640,400", 1, 0), ("large", "1440,900", 2, 0), ("photo", "1440,900", 2, 1)):
        for side, button in (("a", "Pay"), ("b", "Pay $40.00")):
            f = page(f"{name}-{side}", button, photo)
            subprocess.run([BROWSER, "--headless", "--hide-scrollbars", f"--window-size={size}", f"--force-device-scale-factor={scale}", f"--user-data-dir={HERE}/profile", f"--screenshot={f.with_suffix('.png')}", f"file://{f}"], check=True, capture_output=True)
fixtures()
def env(root): return {**os.environ, "TWOUP_DIR": str(root), "TWOUP_GH": "off"}
def run(bin, root, *a, ok=(0,)):
    t = time.perf_counter(); p = subprocess.run([bin, *a], env=env(root), capture_output=True, text=True, cwd=HERE); dt = (time.perf_counter() - t) * 1000
    assert p.returncode in ok, (a, p.returncode, p.stdout, p.stderr)
    return dt
def new(): return pathlib.Path(tempfile.mkdtemp(prefix="twoup-bench-", dir=HERE))
def story(root, repo, pr, decided=None, rev=1):
    d = root / f"{repo.replace('/', '_')}-{pr}"; d.mkdir(parents=True, exist_ok=True)
    (d / "story.json").write_text(json.dumps(dict(repo=repo, pr=pr, title="T", ask="A", agent="G", revision=rev, added=1, before=None, after=None, metrics=[dict(name="Load", before=2, after=1, unit="ms")])))
    if decided: decide(d, rev, decided)
    return d
def decide(d, rev, verdict, **k):
    t = d / ".d.tmp"; t.write_text(json.dumps(dict(revision=rev, verdict=verdict, requests=[] if verdict == "approved" else ["Fix it"], **k))); os.rename(t, d / "decision.json")
R = {}
def rec(name, by, unit="ms"):
    R[name] = [dict(median=statistics.median(v), min=min(v), max=max(v), n=len(v), unit=unit) for v in by]
    print(f"{name:50}", *(f"{r['median']:8.2f} [{r['min']:.2f}-{r['max']:.2f}]" for r in R[name]), unit, f"n={R[name][0]['n']}", flush=True)
def many(name, f, n=N, unit="ms"):
    """One warmup, then n samples of each build, taking turns to go first."""
    by = [[] for _ in BINS]
    for i in range(-1, n):
        for j in range(len(BINS)):
            j = (i + j) % len(BINS); v = f(BINS[j])
            if i >= 0: by[j].append(v)
    rec(name, by, unit)
one = new(); story(one, "acme/shop", 7)
big = new()
for i in range(1000): story(big, f"acme/r{i % 20}", i + 1, "approved" if i % 2 else None)
asked = new()
for i in range(1000):
    d = asked / f"acme_r{i % 20}-{i + 1}"; d.mkdir(); decide(d, 0, "changes", repo=f"acme/r{i % 20}")
empty = new()
for c in ("version", "help", "guide"): many(c, lambda b: run(b, empty, c))
base = ["add", "--repo", "acme/shop", "--title", "T", "--agent", "G"]
k = [0]
def add(bin, root, *a):
    k[0] += 1; return run(bin, root, *base, "--ask", f"A{k[0]}", "--pr", str(k[0] % 5 + 1), *a)
w = new()
many("add, metric only", lambda b: add(b, w, "--metric", "Load,2,1,ms"))
many("add, metric only, 1000 PRs in inbox", lambda b: add(b, big, "--metric", "Load,2,1,ms"))
for s in ("small", "large", "photo"): many(f"add, two {s} PNGs", lambda b: add(b, w, "--before", str(HERE / f"{s}-a.png"), "--after", str(HERE / f"{s}-b.png")))
many("add, two HTML pages", lambda b: add(b, w, "--before", str(HERE / "large-a.html"), "--after", str(HERE / "large-b.html")), max(5, N // 3))
many("reply, empty inbox (exit 1)", lambda b: run(b, empty, "reply", "--repo", "acme/shop", "--pr", "7", ok=(1,)))
many("reply, waiting", lambda b: run(b, one, "reply", "--repo", "acme/shop", "--pr", "7", ok=(2,)))
many("reply, decided, 1000 PRs in inbox", lambda b: run(b, big, "reply", "--repo", "acme/r1", "--pr", "2"))
many("reply, short name, 1000 requests without evidence", lambda b: run(b, asked, "reply", "--repo", "r1", "--pr", "2", ok=(0, 1)))
rev = [1]
def lag(bin):
    rev[0] += 1; d = story(one, "acme/shop", 7, rev=rev[0])
    p = subprocess.Popen([bin, "reply", "--repo", "acme/shop", "--pr", "7", "--wait", "20"], env=env(one), stdout=subprocess.PIPE)
    time.sleep(0.25 + random.random() * 0.4); t = time.perf_counter(); decide(d, rev[0], "approved"); p.communicate()
    assert p.returncode == 0
    return (time.perf_counter() - t) * 1000
many("reply --wait, decision to answer", lag)
story(one, "acme/shop", 8)
# Five of each at once, each counted on its own.
ps = [[subprocess.Popen([b, "reply", "--repo", "acme/shop", "--pr", "8", "--wait", "10"], env=env(one), stdout=subprocess.DEVNULL) for b in BINS] for _ in range(5)]
time.sleep(5)
# Not ru_maxrss: it starts from the size of this script.
peak = [[int(next(l for l in open(f"/proc/{p.pid}/status") if l.startswith("VmHWM")).split()[1]) / 1024 for p in by] for by in zip(*ps)]
use = [[os.wait4(p.pid, 0)[2] for p in by] for by in zip(*ps)]
for p in sum(ps, []): p.returncode = 2
rec("reply --wait, CPU in 10 s", [[(u.ru_utime + u.ru_stime) * 1000 for u in by] for by in use])
rec("reply --wait, wakeups in 10 s", [[u.ru_nvcsw for u in by] for by in use], "")
rec("reply --wait, peak memory", peak, "MiB")
json.dump(R, open(OUT, "w"), indent=1)
