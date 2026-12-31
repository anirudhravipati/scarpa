//! Benchmark harness: synthetic plans at 1k / 10k / 100k segments rendered at
//! 2000 x 1400 (or any requested size), warm-up + timed reps, phase split
//! (display list, binning, raster, PNG) and process memory.

use crate::display::{build_display_list, View};
use crate::plan::parse_plan;
use crate::pngio::encode_rgb_png;
use crate::raster::{render, Method, RasterOpts};
use crate::synth::synth_plan;

#[derive(Clone, Debug)]
pub struct BenchOpts {
    pub segments: usize,
    pub width: u32,
    pub height: u32,
    pub paper_w_um: i64,
    pub paper_h_um: i64,
    /// (method, supersampling factor)
    pub methods: Vec<(Method, u32)>,
    pub reps: usize,
    pub warmup: usize,
    pub threads: usize,
    pub fill_subrows: u32,
    pub seed: u64,
}

impl Default for BenchOpts {
    fn default() -> Self {
        BenchOpts {
            segments: 100_000,
            width: 2000,
            height: 1400,
            paper_w_um: 400_000,
            paper_h_um: 280_000,
            methods: vec![(Method::Analytic, 1), (Method::Ssaa, 4)],
            reps: 7,
            warmup: 2,
            threads: 0,
            fill_subrows: 32,
            seed: 42,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BenchRow {
    pub segments_target: usize,
    pub method: String,
    pub ss: u32,
    pub entities: usize,
    pub prims: usize,
    pub segments: usize,
    pub fills: usize,
    pub dash_pieces: usize,
    pub texts: usize,
    pub width: u32,
    pub height: u32,
    pub threads: usize,
    pub repaint_median_ms: f64,
    pub repaint_min_ms: f64,
    pub repaint_max_ms: f64,
    pub bin_ms: f64,
    pub raster_ms: f64,
    pub dl_ms: f64,
    pub png_ms: f64,
    pub total_ms: f64,
    pub seg_per_s: f64,
    pub mpix_per_s: f64,
    pub working_set_mb: f64,
    pub peak_working_set_mb: f64,
    pub png_bytes: usize,
    pub plan_json_bytes: usize,
    pub parse_ms: f64,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        0.5 * (v[n / 2 - 1] + v[n / 2])
    }
}

pub fn run_bench(opts: &BenchOpts) -> Result<Vec<BenchRow>, String> {
    if opts.reps == 0 {
        return Err("--reps must be >= 1".to_string());
    }
    let view = View::from_size(opts.paper_w_um, opts.paper_h_um, opts.width, opts.height);
    let plan = synth_plan(opts.segments, opts.paper_w_um, opts.paper_h_um, view.px_per_mm, opts.seed);
    // Round-trip through the real JSON boundary so the benchmark measures the
    // same path the CLI uses (parse once, then repaint from the parsed plan).
    let t_json = std::time::Instant::now();
    let json = serde_json::to_string(&plan).map_err(|e| e.to_string())?;
    let _ser_ms = t_json.elapsed().as_secs_f64() * 1000.0;
    let plan_json_bytes = json.len();
    let t_parse = std::time::Instant::now();
    let parsed = parse_plan(&json)?;
    let parse_ms = t_parse.elapsed().as_secs_f64() * 1000.0;

    let dl0 = build_display_list(&parsed, &view);
    let entities = dl0.stats.entities;
    let prims = dl0.prims.len();
    let segments = dl0.stats.strokes;
    let fills = dl0.stats.fills;
    let dash_pieces = dl0.stats.dash_pieces;
    let texts = dl0.stats.texts;
    drop(dl0);

    let w = view.width_px as usize;
    let h = view.height_px as usize;
    let mut rows = Vec::new();
    for &(method, ss) in &opts.methods {
        let ropts = RasterOpts {
            method,
            ss,
            threads: opts.threads,
            fill_subrows: opts.fill_subrows,
            ..RasterOpts::default()
        };
        // warm-up
        for _ in 0..opts.warmup {
            let dl = build_display_list(&parsed, &view);
            let out = render(&dl.prims, w, h, &ropts);
            let _ = encode_rgb_png(out.width, out.height, &out.rgb)?;
        }
        let mut repaint = Vec::with_capacity(opts.reps);
        let mut binned = Vec::with_capacity(opts.reps);
        let mut raster = Vec::with_capacity(opts.reps);
        let mut dl_times = Vec::with_capacity(opts.reps);
        let mut png_times = Vec::with_capacity(opts.reps);
        let mut totals = Vec::with_capacity(opts.reps);
        let mut png_bytes = 0usize;
        let mut threads_used = 0usize;
        for _ in 0..opts.reps {
            let t0 = std::time::Instant::now();
            let dl = build_display_list(&parsed, &view);
            let dl_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let t1 = std::time::Instant::now();
            let out = render(&dl.prims, w, h, &ropts);
            let repaint_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let t2 = std::time::Instant::now();
            let png = encode_rgb_png(out.width, out.height, &out.rgb)?;
            let png_ms = t2.elapsed().as_secs_f64() * 1000.0;
            threads_used = out.stats.threads_used;
            png_bytes = png.len();
            repaint.push(repaint_ms);
            binned.push(out.stats.bin_ms);
            raster.push(out.stats.raster_ms);
            dl_times.push(dl_ms);
            png_times.push(png_ms);
            totals.push(dl_ms + repaint_ms + png_ms);
        }
        let repaint_min = repaint.iter().cloned().fold(f64::INFINITY, f64::min);
        let repaint_max = repaint.iter().cloned().fold(0.0f64, f64::max);
        let repaint_median = median(&mut repaint);
        let (ws, peak) = process_memory_bytes().unwrap_or((0, 0));
        let per_s = if repaint_median > 0.0 { segments as f64 / (repaint_median / 1000.0) } else { 0.0 };
        let mpix = if repaint_median > 0.0 {
            (w * h) as f64 / 1e6 / (repaint_median / 1000.0)
        } else {
            0.0
        };
        rows.push(BenchRow {
            segments_target: opts.segments,
            method: method.name().to_string(),
            ss: if method == Method::Ssaa { ss } else { 1 },
            entities,
            prims,
            segments,
            fills,
            dash_pieces,
            texts,
            width: view.width_px,
            height: view.height_px,
            threads: threads_used,
            repaint_median_ms: repaint_median,
            repaint_min_ms: repaint_min,
            repaint_max_ms: repaint_max,
            bin_ms: median(&mut binned),
            raster_ms: median(&mut raster),
            dl_ms: median(&mut dl_times),
            png_ms: median(&mut png_times),
            total_ms: median(&mut totals),
            seg_per_s: per_s,
            mpix_per_s: mpix,
            working_set_mb: ws as f64 / (1024.0 * 1024.0),
            peak_working_set_mb: peak as f64 / (1024.0 * 1024.0),
            png_bytes,
            plan_json_bytes,
            parse_ms,
        });
    }
    Ok(rows)
}

pub fn format_row(r: &BenchRow) -> String {
    format!(
        "segments={} (target {}) entities={} prims={} fills={} dashes={} texts={} | {} ss={} threads={} {}x{} | repaint ms median={:.2} min={:.2} max={:.2} (bin {:.2} + raster {:.2}) | {:.2} Mseg/s {:.1} Mpix/s | dl {:.2} ms png {:.2} ms total {:.2} ms | rss {:.1} MB peak {:.1} MB | png {} B plan {} B parse {:.2} ms",
        r.segments,
        r.segments_target,
        r.entities,
        r.prims,
        r.fills,
        r.dash_pieces,
        r.texts,
        r.method,
        r.ss,
        r.threads,
        r.width,
        r.height,
        r.repaint_median_ms,
        r.repaint_min_ms,
        r.repaint_max_ms,
        r.bin_ms,
        r.raster_ms,
        r.seg_per_s / 1e6,
        r.mpix_per_s,
        r.dl_ms,
        r.png_ms,
        r.total_ms,
        r.working_set_mb,
        r.peak_working_set_mb,
        r.png_bytes,
        r.plan_json_bytes,
        r.parse_ms
    )
}

/// A compact machine-readable JSON object (one per line) for pasting into
/// reports or spreadsheets.
pub fn row_json(r: &BenchRow) -> String {
    format!(
        "{{\"segments\":{},\"segments_target\":{},\"entities\":{},\"prims\":{},\"fills\":{},\"dashes\":{},\"texts\":{},\"method\":\"{}\",\"ss\":{},\"threads\":{},\"width\":{},\"height\":{},\"repaint_median_ms\":{:.3},\"repaint_min_ms\":{:.3},\"repaint_max_ms\":{:.3},\"bin_ms\":{:.3},\"raster_ms\":{:.3},\"dl_ms\":{:.3},\"png_ms\":{:.3},\"total_ms\":{:.3},\"seg_per_s\":{:.1},\"mpix_per_s\":{:.2},\"working_set_mb\":{:.2},\"peak_working_set_mb\":{:.2},\"png_bytes\":{},\"plan_json_bytes\":{},\"parse_ms\":{:.3}}}",
        r.segments,
        r.segments_target,
        r.entities,
        r.prims,
        r.fills,
        r.dash_pieces,
        r.texts,
        r.method,
        r.ss,
        r.threads,
        r.width,
        r.height,
        r.repaint_median_ms,
        r.repaint_min_ms,
        r.repaint_max_ms,
        r.bin_ms,
        r.raster_ms,
        r.dl_ms,
        r.png_ms,
        r.total_ms,
        r.seg_per_s,
        r.mpix_per_s,
        r.working_set_mb,
        r.peak_working_set_mb,
        r.png_bytes,
        r.plan_json_bytes,
        r.parse_ms
    )
}

// ------------------------------------------------------------- memory -----

#[cfg(windows)]
mod win_mem {
    use std::ffi::c_void;

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    pub fn process_memory_bytes() -> Option<(usize, usize)> {
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // Safety: valid out-pointer with cb set to its size, current process pseudo-handle.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut pmc, pmc.cb) };
        if ok == 0 {
            None
        } else {
            Some((pmc.working_set_size, pmc.peak_working_set_size))
        }
    }
}

/// (working set, peak working set) in bytes; `None` when unavailable.
pub fn process_memory_bytes() -> Option<(usize, usize)> {
    #[cfg(windows)]
    {
        win_mem::process_memory_bytes()
    }
    #[cfg(not(windows))]
    {
        None
    }
}
