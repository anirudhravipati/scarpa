//! CLI for scarpa-render-proto.
//!
//!   scarpa-render-proto render PLAN.json OUT.png [--dpi 150 | --width W | --size WxH]
//!                       [--method analytic|ssaa] [--ss 4] [--threads N] [--fill-subrows N]
//!   scarpa-render-proto gen OUT.plan.json [--segments N] [--paper-mm WxH] [--px-mm P] [--seed S]
//!   scarpa-render-proto demo OUT.png [--plan OUT.plan.json] [--dpi 127] [--method ...] [--ss N] [--threads N]
//!   scarpa-render-proto bench [--segments 1000,10000,100000] [--px 2000x1400] [--paper-mm 400x280]
//!                       [--methods analytic,ssaa] [--ss 4] [--reps 7] [--warmup 2] [--threads N]
//!                       [--fill-subrows N] [--seed S] [--json OUT.jsonl]
//!   scarpa-render-proto --bench N [bench flags]
//!   scarpa-render-proto --selftest [--ref-n 48]

use scarpa_render_proto::bench::{self, BenchOpts};
use scarpa_render_proto::display::{build_display_list, View};
use scarpa_render_proto::plan::parse_plan;
use scarpa_render_proto::pngio::{encode_rgb_png, write_rgb_png};
use scarpa_render_proto::raster::{render, Method, RasterOpts};
use scarpa_render_proto::selftest::{format_selftest, run_selftest};
use scarpa_render_proto::synth::{demo_plan, synth_plan};
use std::path::PathBuf;
use std::time::Instant;

const VALUE_FLAGS: &[&str] = &[
    "--dpi",
    "--width",
    "--size",
    "--method",
    "--ss",
    "--threads",
    "--fill-subrows",
    "--segments",
    "--paper-mm",
    "--px",
    "--px-mm",
    "--methods",
    "--reps",
    "--warmup",
    "--seed",
    "--ref-n",
    "--plan",
    "--json",
    "--bench",
];

struct Args {
    pos: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse(argv: &[String]) -> Result<Args, String> {
        let mut pos = Vec::new();
        let mut flags = Vec::new();
        let mut i = 0;
        while i < argv.len() {
            let a = &argv[i];
            if a.starts_with("--") {
                if VALUE_FLAGS.contains(&a.as_str()) {
                    if i + 1 >= argv.len() {
                        return Err(format!("{a} needs a value"));
                    }
                    flags.push((a.clone(), Some(argv[i + 1].clone())));
                    i += 2;
                } else {
                    flags.push((a.clone(), None));
                    i += 1;
                }
            } else {
                pos.push(a.clone());
                i += 1;
            }
        }
        Ok(Args { pos, flags })
    }
    fn has(&self, name: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == name)
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.flags.iter().rev().find(|(k, _)| k == name).and_then(|(_, v)| v.as_deref())
    }
    fn get_f64(&self, name: &str) -> Result<Option<f64>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(v) => v.parse::<f64>().map(Some).map_err(|_| format!("{name}: not a number: {v:?}")),
        }
    }
    fn get_usize(&self, name: &str) -> Result<Option<usize>, String> {
        match self.get(name) {
            None => Ok(None),
            Some(v) => v.parse::<usize>().map(Some).map_err(|_| format!("{name}: not an integer: {v:?}")),
        }
    }
    fn get_u32(&self, name: &str) -> Result<Option<u32>, String> {
        Ok(self.get_usize(name)?.map(|v| v as u32))
    }
}

fn parse_size(s: &str, what: &str) -> Result<(u32, u32), String> {
    let (a, b) = s
        .split_once('x')
        .or_else(|| s.split_once('X'))
        .ok_or_else(|| format!("{what}: expected WxH, got {s:?}"))?;
    let w = a.trim().parse::<u32>().map_err(|_| format!("{what}: bad width {a:?}"))?;
    let h = b.trim().parse::<u32>().map_err(|_| format!("{what}: bad height {b:?}"))?;
    if w == 0 || h == 0 {
        return Err(format!("{what}: width and height must be positive"));
    }
    Ok((w, h))
}

fn parse_paper_mm(s: &str) -> Result<(i64, i64), String> {
    let (w, h) = parse_size(s, "--paper-mm")?;
    Ok((w as i64 * 1000, h as i64 * 1000))
}

fn parse_methods(s: &str, default_ss: u32) -> Result<Vec<(Method, u32)>, String> {
    let mut out = Vec::new();
    for tok in s.split(',') {
        let t = tok.trim().to_ascii_lowercase();
        if t.is_empty() {
            continue;
        }
        if let Some(rest) = t.strip_prefix("ssaa") {
            let ss = if rest.is_empty() {
                default_ss
            } else {
                rest.parse::<u32>().map_err(|_| format!("bad ssaa variant {t:?}"))?
            };
            if !(1..=8).contains(&ss) {
                return Err("ssaa factor must be 1..=8".to_string());
            }
            out.push((Method::Ssaa, ss));
        } else {
            out.push((Method::parse(&t)?, 1));
        }
    }
    if out.is_empty() {
        return Err("no methods given".to_string());
    }
    Ok(out)
}

fn usage() -> String {
    [
        "usage:",
        "  scarpa-render-proto render PLAN.json OUT.png [--dpi 150 | --width W | --size WxH]",
        "                      [--method analytic|ssaa] [--ss 4] [--threads N] [--fill-subrows N]",
        "  scarpa-render-proto gen OUT.plan.json [--segments N] [--paper-mm WxH] [--px-mm P] [--seed S]",
        "  scarpa-render-proto demo OUT.png [--plan OUT.plan.json] [--dpi 127] [--method analytic|ssaa] [--ss N] [--threads N]",
        "  scarpa-render-proto bench [--segments 1000,10000,100000] [--px 2000x1400] [--paper-mm 400x280]",
        "                      [--methods analytic,ssaa] [--ss 4] [--reps 7] [--warmup 2] [--threads N]",
        "                      [--fill-subrows N] [--seed S] [--json OUT.jsonl]",
        "  scarpa-render-proto --bench N [bench flags]",
        "  scarpa-render-proto --selftest [--ref-n 48]",
    ]
    .join("\n")
}

fn run(argv: &[String]) -> Result<(), String> {
    if argv.is_empty() || argv[0] == "--help" || argv[0] == "-h" || argv[0] == "help" {
        println!("{}", usage());
        return Ok(());
    }
    // top-level flags: --selftest, --bench N
    if argv.iter().any(|a| a == "--selftest") && !argv.iter().any(|a| a == "bench" || a == "render") {
        let args = Args::parse(argv)?;
        let ref_n = args.get_u32("--ref-n")?.unwrap_or(48);
        let rep = run_selftest(ref_n)?;
        print!("{}", format_selftest(&rep));
        return Ok(());
    }
    if let Some(idx) = argv.iter().position(|a| a == "--bench") {
        if idx + 1 < argv.len() && !argv[idx + 1].starts_with("--") {
            let n = argv[idx + 1].parse::<usize>().map_err(|_| "--bench: expected a segment count".to_string())?;
            let mut rest: Vec<String> = argv.to_vec();
            rest.splice(idx..idx + 2, std::iter::empty());
            if let Some(segs) = rest.iter().position(|a| a == "--segments") {
                let _ = segs;
                return Err("use either --bench N or bench --segments ..., not both".to_string());
            }
            return cmd_bench(&rest, Some(vec![n]));
        }
    }

    match argv[0].as_str() {
        "render" => cmd_render(&argv[1..]),
        "gen" => cmd_gen(&argv[1..]),
        "demo" => cmd_demo(&argv[1..]),
        "bench" => cmd_bench(&argv[1..], None),
        "zoo" => cmd_zoo(&argv[1..]),
        other => Err(format!("unknown command {other:?}\n{}", usage())),
    }
}

fn cmd_render(argv: &[String]) -> Result<(), String> {
    let args = Args::parse(argv)?;
    if args.pos.len() != 2 {
        return Err("render needs PLAN.json and OUT.png".to_string());
    }
    let plan_path = PathBuf::from(&args.pos[0]);
    let out_path = PathBuf::from(&args.pos[1]);
    let text = std::fs::read_to_string(&plan_path).map_err(|e| format!("read {}: {e}", plan_path.display()))?;
    let plan = parse_plan(&text)?;
    let view = if let Some(size) = args.get("--size") {
        let (w, h) = parse_size(size, "--size")?;
        View::from_size(plan.paper.width_um, plan.paper.height_um, w, h)
    } else if let Some(w) = args.get_u32("--width")? {
        View::from_width(plan.paper.width_um, plan.paper.height_um, w)
    } else {
        let dpi = args.get_f64("--dpi")?.unwrap_or(150.0);
        View::from_dpi(plan.paper.width_um, plan.paper.height_um, dpi)
    };
    let method = match args.get("--method") {
        Some(m) => Method::parse(m)?,
        None => Method::Analytic,
    };
    let ss = args.get_u32("--ss")?.unwrap_or(4);
    if !(1..=8).contains(&ss) {
        return Err("--ss must be 1..=8".to_string());
    }
    let threads = args.get_usize("--threads")?.unwrap_or(0);
    let fill_subrows = args.get_u32("--fill-subrows")?.unwrap_or(32);
    let opts = RasterOpts { method, ss, threads, fill_subrows, ..RasterOpts::default() };
    let t0 = Instant::now();
    let dl = build_display_list(&plan, &view);
    let dl_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let out = render(&dl.prims, view.width_px as usize, view.height_px as usize, &opts);
    let render_ms = t1.elapsed().as_secs_f64() * 1000.0;
    let t2 = Instant::now();
    let bytes = write_rgb_png(&out_path, out.width, out.height, &out.rgb)?;
    let png_ms = t2.elapsed().as_secs_f64() * 1000.0;
    println!(
        "rendered {} -> {}  {}x{} px  {:.4} px/mm (dpi {:.2})  method={} ss={} threads={}{}",
        plan_path.display(),
        out_path.display(),
        out.width,
        out.height,
        view.px_per_mm,
        view.px_per_mm * 25.4,
        method.name(),
        if method == Method::Ssaa { ss } else { 1 },
        out.stats.threads_used,
        if plan.name.is_empty() { String::new() } else { format!("  plan={}", plan.name) }
    );
    println!(
        "  entities={} strokes={} fills={} dashes={} arc_chords={} texts={} skipped={} | prims={} tiles={} ({} non-empty) binned_refs={}",
        dl.stats.entities,
        dl.stats.strokes,
        dl.stats.fills,
        dl.stats.dash_pieces,
        dl.stats.arc_chords,
        dl.stats.texts,
        dl.stats.skipped,
        dl.prims.len(),
        out.stats.tiles,
        out.stats.tiles_nonempty,
        out.stats.binned_refs
    );
    println!(
        "  dl {:.2} ms | bin {:.2} ms + raster {:.2} ms = render {:.2} ms | png {:.2} ms | png bytes {} | peak rss {:.1} MB",
        dl_ms,
        out.stats.bin_ms,
        out.stats.raster_ms,
        render_ms,
        png_ms,
        bytes,
        bench::process_memory_bytes().map(|(_, p)| p as f64 / 1048576.0).unwrap_or(0.0)
    );
    Ok(())
}

fn cmd_gen(argv: &[String]) -> Result<(), String> {
    let args = Args::parse(argv)?;
    if args.pos.len() != 1 {
        return Err("gen needs OUT.plan.json".to_string());
    }
    let segments = args.get_usize("--segments")?.unwrap_or(1000);
    let (w_um, h_um) = match args.get("--paper-mm") {
        Some(s) => parse_paper_mm(s)?,
        None => (420_000, 297_000),
    };
    let px_per_mm = args.get_f64("--px-mm")?.unwrap_or(5.0);
    let seed = args.get("--seed").and_then(|s| s.parse::<u64>().ok()).unwrap_or(42);
    let plan = synth_plan(segments, w_um, h_um, px_per_mm, seed);
    let json = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
    let out = PathBuf::from(&args.pos[0]);
    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(&out, format!("{json}\n")).map_err(|e| format!("write {}: {e}", out.display()))?;
    println!(
        "wrote {}  entities={} target_segments={} (tuned for {:.2} px/mm)  bytes={}",
        out.display(),
        plan.entities.len(),
        segments,
        px_per_mm,
        json.len() + 1
    );
    Ok(())
}

fn cmd_demo(argv: &[String]) -> Result<(), String> {
    let args = Args::parse(argv)?;
    if args.pos.len() != 1 {
        return Err("demo needs OUT.png".to_string());
    }
    let plan = demo_plan();
    if let Some(p) = args.get("--plan") {
        let json = serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())?;
        let path = PathBuf::from(p);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
        }
        std::fs::write(&path, format!("{json}\n")).map_err(|e| format!("write {}: {e}", path.display()))?;
        println!("wrote {}  entities={}", path.display(), plan.entities.len());
    }
    let dpi = args.get_f64("--dpi")?.unwrap_or(127.0);
    let view = View::from_dpi(plan.paper.width_um, plan.paper.height_um, dpi);
    let method = match args.get("--method") {
        Some(m) => Method::parse(m)?,
        None => Method::Analytic,
    };
    let ss = args.get_u32("--ss")?.unwrap_or(4);
    let threads = args.get_usize("--threads")?.unwrap_or(0);
    let opts = RasterOpts { method, ss, threads, ..RasterOpts::default() };
    let dl = build_display_list(&plan, &view);
    let t = Instant::now();
    let out = render(&dl.prims, view.width_px as usize, view.height_px as usize, &opts);
    let render_ms = t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let path = PathBuf::from(&args.pos[0]);
    let bytes = write_rgb_png(&path, out.width, out.height, &out.rgb)?;
    let png_ms = t.elapsed().as_secs_f64() * 1000.0;
    println!(
        "demo -> {}  {}x{} px (dpi {:.1}, {:.2} px/mm)  method={} ss={}  entities={} strokes={} fills={} dashes={} texts={}  render {:.2} ms  png {:.2} ms  png bytes {}",
        path.display(),
        out.width,
        out.height,
        dpi,
        view.px_per_mm,
        method.name(),
        if method == Method::Ssaa { ss } else { 1 },
        dl.stats.entities,
        dl.stats.strokes,
        dl.stats.fills,
        dl.stats.dash_pieces,
        dl.stats.texts,
        render_ms,
        png_ms,
        bytes
    );
    Ok(())
}

/// Render the `--selftest` coverage zoo with one method (or `ref` for the
/// brute-force supersampled reference) to a PNG, and optionally print diff
/// statistics against the reference.
fn cmd_zoo(argv: &[String]) -> Result<(), String> {
    let args = Args::parse(argv)?;
    if args.pos.len() != 1 {
        return Err("zoo needs OUT.png".to_string());
    }
    let plan = scarpa_render_proto::selftest::selftest_plan();
    let view = View::from_size(
        plan.paper.width_um,
        plan.paper.height_um,
        scarpa_render_proto::selftest::SELFTEST_W,
        scarpa_render_proto::selftest::SELFTEST_H,
    );
    let dl = build_display_list(&plan, &view);
    let w = view.width_px as usize;
    let h = view.height_px as usize;
    let method = args.get("--method").unwrap_or("analytic");
    let rgb = if method == "ref" {
        let n = args.get_u32("--ref-n")?.unwrap_or(48);
        scarpa_render_proto::raster::render_reference(&dl.prims, w, h, n)
    } else {
        let m = Method::parse(method)?;
        let ss = args.get_u32("--ss")?.unwrap_or(4);
        let threads = args.get_usize("--threads")?.unwrap_or(0);
        let opts = RasterOpts { method: m, ss, threads, ..RasterOpts::default() };
        render(&dl.prims, w, h, &opts).rgb
    };
    let path = PathBuf::from(&args.pos[0]);
    let bytes = write_rgb_png(&path, view.width_px, view.height_px, &rgb)?;
    println!("zoo {} -> {}  method={}  {}x{} px  png bytes {}  strokes={} fills={}", plan.name, path.display(), method, w, h, bytes, dl.stats.strokes, dl.stats.fills);
    Ok(())
}

fn cmd_bench(argv: &[String], forced_segments: Option<Vec<usize>>) -> Result<(), String> {
    let args = Args::parse(argv)?;
    if !args.pos.is_empty() {
        return Err(format!("unexpected bench argument {:?}", args.pos[0]));
    }
    let segments_list: Vec<usize> = match forced_segments {
        Some(v) => v,
        None => match args.get("--segments") {
            Some(s) => {
                let mut v = Vec::new();
                for tok in s.split(',') {
                    let t = tok.trim();
                    if t.is_empty() {
                        continue;
                    }
                    v.push(t.parse::<usize>().map_err(|_| format!("--segments: bad number {t:?}"))?);
                }
                if v.is_empty() {
                    return Err("--segments: empty list".to_string());
                }
                v
            }
            None => vec![1000, 10_000, 100_000],
        },
    };
    let (width, height) = match args.get("--px") {
        Some(s) => parse_size(s, "--px")?,
        None => (2000, 1400),
    };
    let (paper_w_um, paper_h_um) = match args.get("--paper-mm") {
        Some(s) => parse_paper_mm(s)?,
        None => (400_000, 280_000),
    };
    let ss = args.get_u32("--ss")?.unwrap_or(4);
    let methods = match args.get("--methods") {
        Some(s) => parse_methods(s, ss)?,
        None => vec![(Method::Analytic, 1), (Method::Ssaa, ss)],
    };
    let reps = args.get_usize("--reps")?.unwrap_or(7);
    let warmup = args.get_usize("--warmup")?.unwrap_or(2);
    let threads = args.get_usize("--threads")?.unwrap_or(0);
    let fill_subrows = args.get_u32("--fill-subrows")?.unwrap_or(32);
    let seed = args.get("--seed").and_then(|s| s.parse::<u64>().ok()).unwrap_or(42);
    if reps == 0 {
        return Err("--reps must be >= 1".to_string());
    }
    let mut json_lines: Vec<String> = Vec::new();
    for &segments in &segments_list {
        let opts = BenchOpts {
            segments,
            width,
            height,
            paper_w_um,
            paper_h_um,
            methods: methods.clone(),
            reps,
            warmup,
            threads,
            fill_subrows,
            seed,
        };
        let rows = bench::run_bench(&opts)?;
        for r in &rows {
            println!("{}", bench::format_row(r));
            json_lines.push(bench::row_json(r));
        }
    }
    if let Some(json_path) = args.get("--json") {
        let path = PathBuf::from(json_path);
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
        }
        std::fs::write(&path, format!("{}\n", json_lines.join("\n"))).map_err(|e| format!("write {}: {e}", path.display()))?;
        println!("wrote {} ({} rows)", path.display(), json_lines.len());
    }
    Ok(())
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&argv) {
        eprintln!("scarpa-render-proto: {e}");
        std::process::exit(1);
    }
}

// Keep encode_rgb_png referenced from lib users / tests through the CLI too.
#[allow(dead_code)]
fn _touch_encode(w: u32, h: u32, rgb: &[u8]) -> Result<Vec<u8>, String> {
    encode_rgb_png(w, h, rgb)
}
