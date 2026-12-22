//! Release-mode stress and micro-benchmarks driven by Rune's headless `Runtime` and `ImageCache`.
//! Run with: `cargo test --release perf_ -- --ignored --nocapture --test-threads=1`

use super::*;
use crate::data::{Capture, Evidence, Finding, Met, Pr, Status};
use crate::inbox::{Number, Region, Shot, Story};
use rune::{Env, ImageCache, Key, KeyEvent, Runtime};
use std::sync::Arc;
use std::time::Instant;

struct Stats {
    median: f64,
    p95: f64,
    min: f64,
    max: f64,
    iqr: f64,
}

fn summarize(mut vals: Vec<f64>) -> Stats {
    vals.sort_by(|a, b| a.total_cmp(b));
    let n = vals.len();
    let pct = |p: f64| -> f64 {
        let idx = ((n as f64 - 1.0) * p).round() as usize;
        vals[idx.min(n - 1)]
    };
    let median = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) * 0.5
    };
    Stats {
        median,
        p95: pct(0.95),
        min: vals[0],
        max: vals[n - 1],
        iqr: pct(0.75) - pct(0.25),
    }
}

fn print_stats(label: &str, vals: Vec<f64>, unit: &str) {
    let s = summarize(vals);
    println!(
        "BENCH {label}: median={:.3}{unit} p95={:.3}{unit} min={:.3}{unit} max={:.3}{unit} iqr={:.3}{unit}",
        s.median, s.p95, s.min, s.max, s.iqr
    );
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..12 {
        rt.frame(1.0 / 60.0);
    }
}

fn make_500_pr_app() -> App {
    let mut app = App::new();
    let repos = ["harbor-web", "harbor-api", "harbor-mobile", "harbor-worker"];
    let agents = ["Claude Code", "Codex", "Cursor"];
    for i in 0..500usize {
        let repo = repos[i % repos.len()];
        let agent = agents[i % agents.len()];
        let st = match i % 4 {
            0 => Status::New,
            1 => Status::Decision,
            2 => Status::Ready,
            _ => Status::Agent,
        };
        let title: &'static str =
            format!("PR #{}: improve pipeline stage {}", 1000 + i, i % 17).leak();
        let pr: &'static Pr = Box::leak(Box::new(Pr {
            id: 1000 + i as u32,
            repo,
            agent,
            age: "12m",
            added: None,
            title,
            prompt: &[("Ship the requested change cleanly.", true)],
            findings: if st == Status::Decision {
                &[Finding {
                    title: "Edge case not handled",
                    place: "src/worker.rs:42",
                    request: "Handle the edge case.",
                    evidence: 0,
                }]
            } else {
                &[]
            },
            results: &[(Met::Yes, "Requested change", "Implemented", "src/worker.rs")],
            checks: &[("CI", "passed", true)],
            undo: "Safe to revert.",
            evidence: if i % 2 == 0 {
                &[Evidence::Interface(Capture::Invoices), Evidence::Code]
            } else {
                &[
                    Evidence::Performance(&crate::data::INVOICES),
                    Evidence::Code,
                ]
            },
            code: &[("src/worker.rs", "fn run() {}\n", "fn run() { work(); }\n")],
            notes: &[],
            nitpicks: (i % 12) as u32,
            working_on: None,
            note: None,
        }));
        app.prs.push(pr);
        app.status.push(st);
        app.asked.push(Vec::new());
        app.diffs.push(diff_of(pr));
    }
    app.open(0); // PR #482 has Capture::Invoices (divider)
    app
}

fn make_large_diff(lines: usize) -> (String, String) {
    let mut old = String::with_capacity(lines * 64);
    let mut new = String::with_capacity(lines * 64);
    for i in 0..lines {
        let base = format!(
            "pub fn handler_step_{i:05}(req: &Request, ctx: &mut Context) -> Result<usize, Error> {{ Ok({i}) }}\n"
        );
        old.push_str(&base);
        if i % 50 == 7 {
            new.push_str(&format!(
                "pub fn handler_step_{i:05}(req: &Request, ctx: &mut Context) -> Result<usize, Error> {{ ctx.touch({i}); Ok({i} + 1) }}\n"
            ));
        } else if i % 100 == 25 {
            new.push_str(&base);
            new.push_str(&format!("// added telemetry line for step {i}\n"));
        } else {
            new.push_str(&base);
        }
    }
    (old, new)
}

fn make_rgba_image(w: u32, h: u32, seed: u32, changed_blocks: &[[u32; 4]]) -> Vec<u8> {
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let row = (y * w * 4) as usize;
        for x in 0..w {
            let o = row + (x * 4) as usize;
            rgba[o] = ((238 + ((x + seed) & 7)) & 0xff) as u8;
            rgba[o + 1] = ((241 + ((y / 8 + seed) & 7)) & 0xff) as u8;
            rgba[o + 2] = 247;
            rgba[o + 3] = 255;
        }
    }
    for &[bx, by, bw, bh] in changed_blocks {
        for y in by..(by + bh).min(h) {
            for x in bx..(bx + bw).min(w) {
                let o = ((y * w + x) * 4) as usize;
                rgba[o] = 35;
                rgba[o + 1] = 105;
                rgba[o + 2] = 215;
                rgba[o + 3] = 255;
            }
        }
    }
    rgba
}

fn read_self_rss_mib() -> (f64, f64) {
    let text = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mut rss = 0.0;
    let mut anon = 0.0;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            rss = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0)
                / 1024.0;
        } else if let Some(rest) = line.strip_prefix("RssAnon:") {
            anon = rest
                .split_whitespace()
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0)
                / 1024.0;
        }
    }
    (rss, anon)
}

#[test]
#[ignore]
fn perf_stress_500_prs() {
    let runs = 5;
    let mut jk_p50s = Vec::new();
    let mut jk_p95s = Vec::new();
    let mut drag_p50s = Vec::new();
    let mut drag_p95s = Vec::new();
    let mut hover_p50s = Vec::new();
    let mut hover_p95s = Vec::new();

    for run in 0..=runs {
        let mut rt = Runtime::new(
            make_500_pr_app(),
            view::view,
            (1440.0, 900.0),
            Env::new(true, 1.0),
        );
        rt.on_key = Some(on_key);
        settle(&mut rt);

        // 1. j/k stepping through PRs
        let mut jk_frames = Vec::new();
        for step in 0..40 {
            let k = if step < 20 { "j" } else { "k" };
            let t0 = Instant::now();
            rt.key(KeyEvent::from(Key::Text(k.into())));
            rt.frame(1.0 / 60.0);
            jk_frames.push(t0.elapsed().as_secs_f64() * 1000.0);
        }

        // 2. Drag divider on PR 0 (Capture::Invoices)
        rt.update(|s, _| s.open(0));
        settle(&mut rt);
        let [cx, cy, cw, ch] = rt.presented("compare").expect("compare").0;
        rt.pointer_down(cx + cw * 0.5, cy + ch * 0.5);
        rt.frame(1.0 / 60.0);
        let mut drag_frames = Vec::new();
        for i in 0..60 {
            let frac = 0.15 + 0.7 * (i as f32 / 59.0);
            let t0 = Instant::now();
            rt.pointer_move(cx + cw * frac, cy + ch * 0.5);
            rt.frame(1.0 / 60.0);
            drag_frames.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        rt.pointer_up(cx + cw * 0.85, cy + ch * 0.5);
        rt.frame(1.0 / 60.0);

        // 3. Hover chart on PR 4 (speed / INVOICES)
        rt.update(|s, _| s.open(4));
        settle(&mut rt);
        let [hx, hy, hw, hh] = rt.presented("chart-hit").expect("chart-hit").0;
        let mut hover_frames = Vec::new();
        for i in 0..60 {
            let frac = i as f32 / 59.0;
            let t0 = Instant::now();
            rt.pointer_move(hx + hw * frac, hy + hh * 0.5);
            rt.frame(1.0 / 60.0);
            hover_frames.push(t0.elapsed().as_secs_f64() * 1000.0);
        }

        if run > 0 {
            let s_jk = summarize(jk_frames);
            jk_p50s.push(s_jk.median);
            jk_p95s.push(s_jk.p95);
            let s_dr = summarize(drag_frames);
            drag_p50s.push(s_dr.median);
            drag_p95s.push(s_dr.p95);
            let s_hv = summarize(hover_frames);
            hover_p50s.push(s_hv.median);
            hover_p95s.push(s_hv.p95);
        }
    }
    print_stats("stress_500_prs_jk_p50", jk_p50s, "ms");
    print_stats("stress_500_prs_jk_p95", jk_p95s, "ms");
    print_stats("stress_500_prs_drag_p50", drag_p50s, "ms");
    print_stats("stress_500_prs_drag_p95", drag_p95s, "ms");
    print_stats("stress_500_prs_hover_p50", hover_p50s, "ms");
    print_stats("stress_500_prs_hover_p95", hover_p95s, "ms");
}

#[test]
#[ignore]
fn perf_stress_5000_line_diff() {
    let (old, new) = make_large_diff(5000);
    let old_s: &'static str = old.leak();
    let new_s: &'static str = new.leak();
    let pr: &'static Pr = Box::leak(Box::new(Pr {
        id: 9001,
        repo: "harbor-api",
        agent: "Codex",
        age: "5m",
        added: None,
        title: "Large 5,000-line refactor",
        prompt: &[("Refactor handlers cleanly.", true)],
        findings: &[],
        results: &[],
        checks: &[("CI", "passed", true)],
        undo: "Safe to revert.",
        evidence: &[Evidence::Code],
        code: Box::leak(Box::new([("src/handlers.rs", old_s, new_s)])),
        notes: &[],
        nitpicks: 0,
        working_on: None,
        note: None,
    }));

    // 1. Measure diff construction (FileDiff::from_texts + DiffState::new)
    let mut build_ms = Vec::new();
    for run in 0..=5 {
        let t0 = Instant::now();
        let d = diff_of(pr);
        let dt = t0.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(d.files().len());
        if run > 0 {
            build_ms.push(dt);
        }
    }
    print_stats("stress_5k_diff_build", build_ms, "ms");

    // 2. Measure opening and scrolling DiffView in Runtime
    let mut open_ms = Vec::new();
    let mut scroll_p50s = Vec::new();
    let mut scroll_p95s = Vec::new();
    for run in 0..=5 {
        let mut app = App::new();
        app.prs.push(pr);
        app.status.push(Status::Ready);
        app.asked.push(Vec::new());
        app.diffs.push(diff_of(pr));
        let idx = app.prs.len() - 1;
        let mut rt = Runtime::new(app, view::view, (1440.0, 900.0), Env::new(true, 1.0));
        settle(&mut rt);

        let t0 = Instant::now();
        rt.update(|s, _| s.open(idx));
        rt.frame(1.0 / 60.0);
        let open_dt = t0.elapsed().as_secs_f64() * 1000.0;
        settle(&mut rt);

        let diff_key = format!("diff-{}", pr.key());
        let [dx, dy, dw, dh] = rt.presented(&diff_key).expect("diff").0;
        let mut scroll_frames = Vec::new();
        for _ in 0..60 {
            let t0 = Instant::now();
            rt.wheel(dx + dw * 0.5, dy + dh * 0.5, -180.0);
            rt.frame(1.0 / 60.0);
            scroll_frames.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        if run > 0 {
            open_ms.push(open_dt);
            let s = summarize(scroll_frames);
            scroll_p50s.push(s.median);
            scroll_p95s.push(s.p95);
        }
    }
    print_stats("stress_5k_diff_first_frame", open_ms, "ms");
    print_stats("stress_5k_diff_scroll_p50", scroll_p50s, "ms");
    print_stats("stress_5k_diff_scroll_p95", scroll_p95s, "ms");
}

#[test]
#[ignore]
fn perf_shoot_and_png_decode() {
    let dir = std::env::temp_dir().join(format!("pr-storyboard-perf-png-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    for &(w, h, tag) in &[
        (2560u32, 1600u32, "2560x1600"),
        (2880u32, 1800u32, "2880x1800"),
    ] {
        let rgba_a = make_rgba_image(w, h, 1, &[[120, 80, 300, 120]]);
        let rgba_b_small = make_rgba_image(
            w,
            h,
            1,
            &[
                [120, 80, 300, 120],
                [1400, 600, 380, 160],
                [200, 1200, 260, 140],
            ],
        );
        let rgba_b_large = make_rgba_image(w, h, 2, &[[100, 100, w - 200, h - 200]]);

        let png_a = rune::encode_png_rgba8(w, h, &rgba_a).unwrap();
        let png_b = rune::encode_png_rgba8(w, h, &rgba_b_small).unwrap();
        let path_a = dir.join(format!("before-{tag}.png"));
        let path_b = dir.join(format!("after-{tag}.png"));
        std::fs::write(&path_a, &png_a).unwrap();
        std::fs::write(&path_b, &png_b).unwrap();
        println!(
            "INFO png_{tag}: before={}KB after={}KB",
            png_a.len() / 1024,
            png_b.len() / 1024
        );

        // 1. shoot::open (single PNG decode)
        let mut open_ms = Vec::new();
        for run in 0..=5 {
            let t0 = Instant::now();
            let px = shoot::open(&path_a).unwrap();
            let dt = t0.elapsed().as_secs_f64() * 1000.0;
            assert_eq!(px.size, [w, h]);
            if run > 0 {
                open_ms.push(dt);
            }
        }
        print_stats(&format!("shoot_open_{tag}"), open_ms, "ms");

        // 2. shoot::changed (small changes & large changes)
        let px_a = shoot::open(&path_a).unwrap();
        let px_b_small = shoot::open(&path_b).unwrap();
        let px_b_large = shoot::Pixels {
            size: [w, h],
            rgba: rgba_b_large,
        };
        let mut ch_small_ms = Vec::new();
        let mut ch_large_ms = Vec::new();
        for run in 0..=5 {
            let t0 = Instant::now();
            let r1 = shoot::changed(&px_a, &px_b_small, 2.0);
            let d1 = t0.elapsed().as_secs_f64() * 1000.0;
            assert!(!r1.is_empty());

            let t1 = Instant::now();
            let r2 = shoot::changed(&px_a, &px_b_large, 2.0);
            let d2 = t1.elapsed().as_secs_f64() * 1000.0;
            assert!(!r2.is_empty());
            if run > 0 {
                ch_small_ms.push(d1);
                ch_large_ms.push(d2);
            }
        }
        print_stats(&format!("shoot_changed_small_{tag}"), ch_small_ms, "ms");
        print_stats(&format!("shoot_changed_large_{tag}"), ch_large_ms, "ms");

        // 3. Pair decode: UI-thread blocking (sync wait) vs non-blocking ImageCache::file dispatch
        let mut sync_pair_ms = Vec::new();
        let mut async_dispatch_ms = Vec::new();
        let mut async_ready_ms = Vec::new();
        let mut pair_bytes = 0usize;
        for run in 0..=5 {
            let cache = ImageCache::new(Arc::new(|| {}));
            // Blocking pair decode (what happens if decoded synchronously on UI thread)
            let t0 = Instant::now();
            let b_raw = std::fs::read(&path_a).unwrap();
            let a_raw = std::fs::read(&path_b).unwrap();
            let i1 = cache.load(b_raw);
            let i2 = cache.load(a_raw);
            let _ = i1.wait().unwrap();
            let _ = i2.wait().unwrap();
            let sync_dt = t0.elapsed().as_secs_f64() * 1000.0;
            pair_bytes = i1.decoded_bytes() + i2.decoded_bytes();
            drop((i1, i2));

            // Non-blocking ImageCache::file dispatch (what App::load_shots does on UI thread)
            let cache2 = ImageCache::new(Arc::new(|| {}));
            let t1 = Instant::now();
            let j1 = cache2.file(&path_a, w.max(h) as f32, 1.0);
            let j2 = cache2.file(&path_b, w.max(h) as f32, 1.0);
            let dispatch_dt = t1.elapsed().as_secs_f64() * 1000.0;
            let _ = j1.wait().unwrap();
            let _ = j2.wait().unwrap();
            let ready_dt = t1.elapsed().as_secs_f64() * 1000.0;
            if run > 0 {
                sync_pair_ms.push(sync_dt);
                async_dispatch_ms.push(dispatch_dt);
                async_ready_ms.push(ready_dt);
            }
        }
        println!(
            "INFO decoded_pair_cpu_bytes_{tag}: {:.2} MiB",
            pair_bytes as f64 / (1024.0 * 1024.0)
        );
        print_stats(&format!("png_pair_sync_blocking_{tag}"), sync_pair_ms, "ms");
        print_stats(
            &format!("png_pair_async_ui_dispatch_{tag}"),
            async_dispatch_ms,
            "ms",
        );
        print_stats(
            &format!("png_pair_async_worker_ready_{tag}"),
            async_ready_ms,
            "ms",
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn perf_inbox_200_stories_and_memory() {
    // Part A: 200 stories in temp PR_STORYBOARD_DIR
    let dir = std::env::temp_dir().join(format!(
        "pr-storyboard-perf-inbox200-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let now = inbox::now();
    for i in 0..200u32 {
        let repo = ["harbor-web", "harbor-api", "harbor-mobile", "harbor-worker"][(i % 4) as usize];
        let s = Story {
            repo: repo.into(),
            pr: 3000 + i,
            title: format!("Story #{i}: improve checkout step"),
            ask: format!("Make step {i} faster."),
            agent: "Claude Code".into(),
            revision: 1,
            added: now - (200 - i) as u64 * 60,
            before: None,
            after: None,
            regions: Vec::new(),
            named: false,
            metrics: vec![Number {
                name: "p95".into(),
                before: 120.0,
                after: 42.0,
                unit: "ms".into(),
                up: false,
            }],
        };
        std::fs::create_dir_all(inbox::folder(&dir, &s.repo, s.pr)).unwrap();
        s.save(&dir).unwrap();
    }

    let mut load_all_ms = Vec::new();
    let mut setup_receive_ms = Vec::new();
    let mut noop_receive_ms = Vec::new();
    for run in 0..=5 {
        let t0 = Instant::now();
        let stories = inbox::load_all(&dir);
        let d_load = t0.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(stories.len(), 200);

        let mut app = App::new();
        app.root = dir.clone();
        let t1 = Instant::now();
        let changed = app.receive(stories.clone());
        let d_recv = t1.elapsed().as_secs_f64() * 1000.0;
        assert!(changed);

        let t2 = Instant::now();
        let changed2 = app.receive(stories);
        let d_noop = t2.elapsed().as_secs_f64() * 1000.0;
        assert!(!changed2);

        if run > 0 {
            load_all_ms.push(d_load);
            setup_receive_ms.push(d_recv);
            noop_receive_ms.push(d_noop);
        }
    }
    print_stats("inbox_200_load_all", load_all_ms, "ms");
    print_stats("inbox_200_receive_initial", setup_receive_ms, "ms");
    print_stats("inbox_200_receive_noop", noop_receive_ms, "ms");
    let _ = std::fs::remove_dir_all(&dir);

    // Part B: Memory walking 20 PRs with real 2880x1800 PNG captures
    let sdir =
        std::env::temp_dir().join(format!("pr-storyboard-perf-shots20-{}", std::process::id()));
    std::fs::create_dir_all(&sdir).unwrap();
    let (w, h) = (2880u32, 1800u32);
    for i in 0..20u32 {
        let folder = inbox::folder(&sdir, "harbor-web", 4000 + i);
        std::fs::create_dir_all(&folder).unwrap();
        let b_rgba = make_rgba_image(w, h, i * 2 + 1, &[[100 + i * 20, 100, 300, 150]]);
        let a_rgba = make_rgba_image(w, h, i * 2 + 2, &[[500 + i * 20, 400, 360, 180]]);
        std::fs::write(
            folder.join("before-1.png"),
            rune::encode_png_rgba8(w, h, &b_rgba).unwrap(),
        )
        .unwrap();
        std::fs::write(
            folder.join("after-1.png"),
            rune::encode_png_rgba8(w, h, &a_rgba).unwrap(),
        )
        .unwrap();
        let s = Story {
            repo: "harbor-web".into(),
            pr: 4000 + i,
            title: format!("Large capture PR #{i}"),
            ask: "Check visual diff.".into(),
            agent: "Claude Code".into(),
            revision: 1,
            added: now - (20 - i) as u64 * 60,
            before: Some(Shot {
                file: "before-1.png".into(),
                size: [w, h],
            }),
            after: Some(Shot {
                file: "after-1.png".into(),
                size: [w, h],
            }),
            regions: vec![Region {
                rect: [500.0, 400.0, 360.0, 180.0],
                label: "Changed".into(),
            }],
            named: false,
            metrics: Vec::new(),
        };
        s.save(&sdir).unwrap();
    }

    let mut app = App::new();
    app.root = sdir.clone();
    app.receive(inbox::load_all(&sdir));
    let mut rt = Runtime::new(app, view::view, (1440.0, 900.0), Env::new(true, 1.0));
    settle(&mut rt);
    let (rss0, anon0) = read_self_rss_mib();
    println!("MEM shots_walk start: rss={rss0:.2}MiB anon={anon0:.2}MiB");
    let mut peak_rss = rss0;
    let mut peak_anon = anon0;
    for i in 0..20 {
        let idx = PRS.len() + i;
        rt.update(|s, _| s.open(idx));
        for img in rt.state.shots.iter().flatten() {
            let _ = img.wait();
        }
        rt.frame(1.0 / 60.0);
        rt.frame(1.0 / 60.0);
        let img_mb: f64 = rt
            .state
            .shots
            .iter()
            .flatten()
            .map(|im| im.decoded_bytes())
            .sum::<usize>() as f64
            / (1024.0 * 1024.0);
        let (rss, anon) = read_self_rss_mib();
        peak_rss = peak_rss.max(rss);
        peak_anon = peak_anon.max(anon);
        if matches!(i, 0 | 4 | 9 | 14 | 19) {
            println!(
                "MEM shots_walk pr={i}: rss={rss:.2}MiB anon={anon:.2}MiB active_shots={img_mb:.2}MiB"
            );
        }
    }
    // Switch back to a sample PR (no real image shots) to see if memory releases
    rt.update(|s, _| s.open(0));
    settle(&mut rt);
    let (rss_end, anon_end) = read_self_rss_mib();
    println!(
        "MEM shots_walk after_release: rss={rss_end:.2}MiB anon={anon_end:.2}MiB peak_rss={peak_rss:.2}MiB peak_anon={peak_anon:.2}MiB"
    );
    let _ = std::fs::remove_dir_all(&sdir);
}
