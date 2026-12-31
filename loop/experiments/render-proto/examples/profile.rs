//! Ad-hoc phase profiler: cargo run --release --example profile
//! Splits the 100k-segment analytic render by primitive class (single thread).

use scarpa_render_proto::display::{build_display_list, DisplayList, Prim, View};
use scarpa_render_proto::raster::{render, Method, RasterOpts};
use scarpa_render_proto::synth::synth_plan;
use std::time::Instant;

fn subset(dl: &DisplayList, keep: impl Fn(&Prim) -> bool) -> Vec<Prim> {
    dl.prims.iter().filter(|p| keep(p)).cloned().collect()
}

fn time(prims: &[Prim], w: usize, h: usize, threads: usize, label: &str) {
    let opts = RasterOpts { method: Method::Analytic, threads, ..RasterOpts::default() };
    let _ = render(prims, w, h, &opts); // warm
    let t = Instant::now();
    let out = render(prims, w, h, &opts);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{label:<28} prims={:<7} threads={:<2} repaint={:8.2} ms (bin {:.2} + raster {:.2})",
        prims.len(),
        threads,
        ms,
        out.stats.bin_ms,
        out.stats.raster_ms
    );
}

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let view = View::from_size(400_000, 280_000, 2000, 1400);
    let plan = synth_plan(n, 400_000, 280_000, view.px_per_mm, 42);
    let dl = build_display_list(&plan, &view);
    let (w, h) = (view.width_px as usize, view.height_px as usize);
    for i in 0..4 {
        let t = Instant::now();
        let d = build_display_list(&plan, &view);
        println!(
            "dl build #{i}: {:.2} ms  prims={} cap={} size_of_prim={}",
            t.elapsed().as_secs_f64() * 1000.0,
            d.prims.len(),
            d.prims.capacity(),
            std::mem::size_of::<Prim>()
        );
    }
    println!(
        "strokes={} fills={} fillset={}",
        dl.stats.strokes,
        dl.prims.iter().filter(|p| matches!(p, Prim::Fill(_))).count(),
        dl.prims.iter().filter(|p| matches!(p, Prim::FillSet(_))).count()
    );
    let proposed = [0x7C, 0x3A, 0xED];
    let is_axis = |s: &scarpa_render_proto::display::Stroke| s.uy == 0.0 || s.ux == 0.0;
    time(&dl.prims, w, h, 1, "all");
    time(&dl.prims, w, h, 16, "all");
    let strokes = subset(&dl, |p| matches!(p, Prim::Stroke(_)));
    time(&strokes, w, h, 1, "strokes only");
    let axis_confirmed = subset(&dl, |p| match p {
        Prim::Stroke(s) => s.color != proposed && is_axis(s),
        _ => false,
    });
    time(&axis_confirmed, w, h, 1, "axis confirmed");
    let oblique_confirmed = subset(&dl, |p| match p {
        Prim::Stroke(s) => s.color != proposed && !is_axis(s),
        _ => false,
    });
    time(&oblique_confirmed, w, h, 1, "oblique confirmed");
    let prop = subset(&dl, |p| match p {
        Prim::Stroke(s) => s.color == proposed,
        _ => false,
    });
    time(&prop, w, h, 1, "proposed dashes");
    time(&subset(&dl, |p| matches!(p, Prim::Fill(_))), w, h, 1, "fills");
    time(&subset(&dl, |p| matches!(p, Prim::FillSet(_))), w, h, 1, "text fillsets");
    let _ = h;

    // count visited pixels and end-band (general) pixels for oblique prims
    {
        let mut visited = 0usize;
        let mut general = 0usize;
        let mut strip = 0usize;
        let mut prims_n = 0usize;
        for p in &dl.prims {
            let Prim::Stroke(s) = p else { continue };
            if s.color == proposed || is_axis(s) {
                continue;
            }
            prims_n += 1;
            let hd = 0.70711f64;
            let lim = s.half + hd;
            let inner = s.half - hd;
            let (ux, uy, len) = (s.ux, s.uy, s.len);
            for py in (s.bbox[1].floor() as i32)..(s.bbox[3].ceil() as i32) {
                let cy = py as f64 + 0.5 - s.a[1];
                let along_a = (-lim - cy * uy) / ux;
                let along_b = (len + lim - cy * uy) / ux;
                let (ax0, ax1) = if along_a <= along_b { (along_a, along_b) } else { (along_b, along_a) };
                let perp_c = cy * ux;
                let p_a = (perp_c - lim) / uy;
                let p_b = (perp_c + lim) / uy;
                let (px_lo, px_hi) = if p_a <= p_b { (p_a, p_b) } else { (p_b, p_a) };
                let x_line = s.a[0] - 0.5;
                let xs = ((x_line + ax0.max(px_lo)).ceil() as i64).max(0);
                let xe = ((x_line + ax1.min(px_hi)).floor() as i64 + 1).min(2000);
                for px in xs..xe {
                    visited += 1;
                    let qx = px as f64 + 0.5 - s.a[0];
                    let along = qx * ux + cy * uy;
                    let perp = -qx * uy + cy * ux;
                    if along < -lim || along > len + lim || perp > lim || perp < -lim {
                        continue;
                    }
                    if along >= hd && along <= len - hd {
                        let _ = inner;
                        strip += 1;
                    } else {
                        general += 1;
                    }
                }
            }
        }
        println!(
            "oblique work: prims={prims_n} visited={visited} ({:.1}/prim) strip_candidates={strip} ({:.1}/prim) general_candidates={general} ({:.1}/prim)",
            visited as f64 / prims_n as f64,
            strip as f64 / prims_n as f64,
            general as f64 / prims_n as f64
        );
    }

    // micro: strip_coverage cost
    {
        let sp = scarpa_render_proto::coverage::StripParams::new(0.7071067811865476, 0.7071067811865476);
        let mut acc = 0.0;
        let t = Instant::now();
        for i in 0..10_000_000usize {
            let perp = ((i % 1000) as f64) * 0.001 - 0.5;
            acc += scarpa_render_proto::coverage::strip_coverage(perp, 0.625, &sp);
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!("strip_coverage micro: {:.2} ns/call (acc {:.2})", ms * 1e6 / 10.0e6, acc);
    }

    // micro: capsule_general cost on end-band pixels of many oblique strokes
    {
        let hd = 0.70711f64;
        let mut args: Vec<(f64, f64, f64, f64, f64, f64)> = Vec::new(); // ux, uy, len, half, along, perp
        let mut n_strokes = 0usize;
        for p in &dl.prims {
            let Prim::Stroke(s) = p else { continue };
            if s.color == proposed || is_axis(s) {
                continue;
            }
            n_strokes += 1;
            if n_strokes % 50 != 0 {
                continue;
            }
            let lim = s.half + hd;
            for py in (s.bbox[1].floor() as i32)..(s.bbox[3].ceil() as i32) {
                for px in (s.bbox[0].floor() as i32)..(s.bbox[2].ceil() as i32) {
                    let qx = px as f64 + 0.5 - s.a[0];
                    let qy = py as f64 + 0.5 - s.a[1];
                    let along = qx * s.ux + qy * s.uy;
                    let perp = -qx * s.uy + qy * s.ux;
                    if along < -lim || along > s.len + lim || perp > lim || perp < -lim {
                        continue;
                    }
                    if !(along >= hd && along <= s.len - hd) {
                        args.push((s.ux, s.uy, s.len, s.half, along, perp));
                    }
                }
            }
        }
        let t = Instant::now();
        let mut acc = 0.0;
        let iters = 2_000_000usize;
        for i in 0..iters {
            let (ux, uy, len, half, a, p) = args[i % args.len()];
            acc += scarpa_render_proto::coverage::capsule_general(ux, uy, len, half, a, p);
        }
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "capsule_general micro (general candidates): {} samples from {} strokes, {:.2} ns/call (acc {:.3})",
            args.len(),
            n_strokes,
            ms * 1e6 / iters as f64,
            acc
        );
    }
}
