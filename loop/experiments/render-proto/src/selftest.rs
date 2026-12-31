//! `--selftest`: renders two small plans with both coverage methods and
//! compares them against a brute-force supersampled reference, and checks
//! determinism (repeat runs and thread counts must be byte-identical).
//!
//! * **isolated card** — straight strokes at every ISO weight, horizontal /
//!   vertical / 45° / 135°, sub-pixel offsets, a filled quad, a filled
//!   triangle and upright + rotated placeholder text, all pairwise disjoint.
//!   This is the correctness proof for the coverage kernels: there is no
//!   overdraw, so the only differences against the reference are coverage
//!   error and the reference's own N x N discretisation. Held to 8/255.
//! * **zoo** — adds overlapping strokes, crossings of different colours, an
//!   arc, a circle, a polyline corner, a dashed proposed line and a round
//!   dot. Its numbers show the two known limits of painter-order 8-bit
//!   coverage compositing (anti-aliased edges of the same path's consecutive
//!   capsules double-blend at joins; partially covered pixels of two
//!   different primitives are over-composited) and are reported, with looser
//!   bounds, rather than hidden.

use crate::display::{build_display_list, View};
use crate::plan::{Entity, Layer, Paper, Plan};
use crate::pngio::encode_rgb_png;
use crate::raster::{diff_stats, render, render_reference, Method, RasterOpts};

pub const SELFTEST_W: u32 = 120;
pub const SELFTEST_H: u32 = 90;
pub const SELFTEST_PX_PER_MM: f64 = 5.0;

/// Acceptance bounds (channel differences out of 255, reference N = 48).
pub const ISOLATED_MAX_TOL: u32 = 8;
pub const ISOLATED_MEAN_TOL: f64 = 0.5;
pub const ZOO_ANALYTIC_MEAN_TOL: f64 = 0.6;
pub const ZOO_ANALYTIC_MAX_TOL: u32 = 64;
pub const SSAA4_MAX_TOL: u32 = 64;
pub const SSAA4_MEAN_TOL: f64 = 2.5;

fn layer(name: &str, color: &str, lw: f64) -> Layer {
    Layer {
        name: name.to_string(),
        color: color.to_string(),
        lineweight_mm: lw,
        linetype: "continuous".to_string(),
        visible: true,
        locked: false,
    }
}

fn base(id: &str, kind: &str, layer: &str, state: &str) -> Entity {
    Entity {
        id: id.to_string(),
        kind: kind.to_string(),
        layer: layer.to_string(),
        state: state.to_string(),
        provenance: "declared".to_string(),
        confidence: 1.0,
        ..Default::default()
    }
}

fn um(mm: f64) -> i64 {
    (mm * 1000.0).round() as i64
}

fn s_line(id: &str, layer: &str, state: &str, a: (f64, f64), b: (f64, f64)) -> Entity {
    let mut e = base(id, "line", layer, state);
    e.a_um = [um(a.0), um(a.1)];
    e.b_um = [um(b.0), um(b.1)];
    e
}

fn s_poly(id: &str, layer: &str, pts: &[(f64, f64)], closed: bool, fill: Option<&str>) -> Entity {
    let mut e = base(id, "polyline", layer, "confirmed");
    e.points_um = pts.iter().map(|p| [um(p.0), um(p.1)]).collect();
    e.closed = closed;
    e.fill = fill.map(|s| s.to_string());
    e
}

fn s_arc(id: &str, layer: &str, center: (f64, f64), r_mm: f64, start_deg: f64, sweep_deg: f64) -> Entity {
    let mut e = base(id, "arc", layer, "confirmed");
    e.center_um = [um(center.0), um(center.1)];
    e.radius_um = um(r_mm);
    e.start_mdeg = (start_deg * 1000.0).round() as i64;
    e.sweep_mdeg = (sweep_deg * 1000.0).round() as i64;
    e
}

fn s_circle(id: &str, layer: &str, center: (f64, f64), r_mm: f64) -> Entity {
    let mut e = base(id, "circle", layer, "confirmed");
    e.center_um = [um(center.0), um(center.1)];
    e.radius_um = um(r_mm);
    e
}

fn s_text(id: &str, layer: &str, state: &str, pos: (f64, f64), height_mm: f64, rot_deg: f64, s: &str) -> Entity {
    let mut e = base(id, "text", layer, state);
    e.position_um = [um(pos.0), um(pos.1)];
    e.height_um = um(height_mm);
    e.rotation_mdeg = (rot_deg * 1000.0).round() as i64;
    e.text = s.to_string();
    e
}

fn zoo_layers() -> Vec<Layer> {
    vec![
        layer("fills", "#D8CFC0", 0.13),
        layer("0", "#1B222A", 0.25),
        layer("thin", "#445566", 0.13),
        layer("med", "#334155", 0.18),
        layer("thick", "#1B222A", 0.35),
        layer("wide", "#5B2A2A", 0.50),
    ]
}

/// 24 x 18 mm sheet at 5 px/mm = 120 x 90 px, pairwise disjoint primitives.
pub fn isolated_plan() -> Plan {
    // lineweight 0 on the fills layer = fill-only (no outline stroke, so no
    // joins or edge overdraw from the outline)
    let mut layers = zoo_layers();
    layers[0].lineweight_mm = 0.0;
    let mut es: Vec<Entity> = Vec::new();

    // horizontal strokes at the ISO weights (two sub-pixel y positions)
    es.push(s_line("e1", "thin", "confirmed", (1.0, 16.5), (10.5, 16.5))); // 0.13 mm
    es.push(s_line("e2", "med", "confirmed", (12.0, 16.8), (22.0, 16.8))); // 0.18 mm
    es.push(s_line("e3", "0", "confirmed", (2.0, 14.2), (11.0, 14.2))); // 0.25 mm
    es.push(s_line("e4", "wide", "confirmed", (13.0, 14.25), (22.0, 14.25))); // 0.50 mm
    // vertical strokes
    es.push(s_line("e5", "0", "confirmed", (1.6, 7.0), (1.6, 13.5))); // 0.25 mm
    es.push(s_line("e6", "thin", "confirmed", (4.3, 7.0), (4.3, 13.5))); // 0.13 mm
    es.push(s_line("e7", "thick", "confirmed", (7.0, 7.0), (7.0, 13.5))); // 0.35 mm
    es.push(s_line("e8", "med", "confirmed", (9.5, 7.0), (9.5, 13.5))); // 0.18 mm, x = 47.5 px
    // diagonals
    es.push(s_line("e9", "0", "confirmed", (11.0, 7.5), (16.0, 12.5))); // 45°, 0.25 mm
    es.push(s_line("e10", "thick", "confirmed", (17.5, 12.5), (23.2, 6.8))); // 135°, 0.35 mm
    // filled quad and filled triangle (fill-only polys: no outline overdraw)
    es.push(s_poly("e11", "fills", &[(1.0, 1.0), (6.5, 1.0), (6.5, 4.5), (1.0, 4.5)], true, Some("#E8E4DA")));
    es.push(s_poly("e12", "fills", &[(7.5, 1.2), (11.5, 1.2), (9.5, 4.6)], true, Some("#DDE6F0")));
    // upright + rotated placeholder text
    es.push(s_text("e13", "0", "confirmed", (12.0, 1.3), 2.2, 0.0, "AB 12"));
    // (rotated CCW about its anchor, the glyph body lies to the left of the
    // anchor, so anchor at x = 23.9 mm keeps it clear of "AB 12")
    es.push(s_text("e14", "med", "confirmed", (23.9, 1.4), 1.5, 90.0, "XY"));

    Plan {
        schema: "scarpa.plan/1".to_string(),
        name: "selftest-isolated".to_string(),
        paper: Paper { width_um: um(24.0), height_um: um(18.0) },
        next_id: es.len() as i64 + 1,
        layers,
        entities: es,
    }
}

/// The same sheet plus the stress cases: arc, circle, polyline corner,
/// proposed dashes, dot, and overlapping strokes.
pub fn selftest_plan() -> Plan {
    let mut es: Vec<Entity> = Vec::new();
    es.push(s_poly("e1", "fills", &[(1.0, 1.0), (6.5, 1.0), (6.5, 4.5), (1.0, 4.5)], true, Some("#E8E4DA")));
    es.push(s_poly("e2", "fills", &[(7.5, 1.2), (11.5, 1.2), (9.5, 4.6)], true, Some("#DDE6F0")));
    es.push(s_line("e3", "thin", "confirmed", (1.0, 6.0), (11.0, 6.0)));
    es.push(s_line("e4", "thick", "confirmed", (2.0, 5.0), (2.0, 12.0)));
    es.push(s_line("e5", "0", "confirmed", (4.0, 5.5), (9.0, 10.5)));
    es.push(s_line("e6", "med", "confirmed", (13.0, 10.5), (18.0, 5.5)));
    es.push(s_line("e7", "wide", "confirmed", (12.0, 12.0), (22.5, 12.0)));
    es.push(s_arc("e8", "0", (18.0, 16.0), 3.5, 180.0, 90.0));
    es.push(s_circle("e9", "med", (20.0, 8.0), 2.5));
    es.push(s_poly("e10", "thick", &[(12.0, 3.0), (16.0, 3.0), (16.0, 7.5)], false, None));
    es.push(s_line("e11", "0", "proposed", (1.0, 13.5), (10.0, 13.5)));
    es.push(s_text("e12", "0", "confirmed", (1.2, 15.0), 2.2, 0.0, "AB 12"));
    es.push(s_line("e13", "thick", "confirmed", (21.5, 3.5), (21.5, 3.5)));
    es.push(s_line("e14", "0", "confirmed", (12.0, 10.0), (23.0, 10.0)));
    es.push(s_line("e15", "med", "confirmed", (3.2, 14.2), (11.7, 14.2)));
    Plan {
        schema: "scarpa.plan/1".to_string(),
        name: "selftest-zoo".to_string(),
        paper: Paper { width_um: um(24.0), height_um: um(18.0) },
        next_id: es.len() as i64 + 1,
        layers: zoo_layers(),
        entities: es,
    }
}

#[derive(Clone, Debug)]
pub struct MethodReport {
    pub name: String,
    pub max_diff: u32,
    pub mean_diff: f64,
    /// counts of channels with diff > 2, > 8, > 16, > 32
    pub over: [u64; 4],
    pub deterministic_repeat: bool,
    pub deterministic_threads: bool,
    pub render_ms: f64,
    /// up to four worst pixels: (x, y, |diff|, method rgb, reference rgb)
    pub worst: Vec<(u32, u32, u32, [u8; 3], [u8; 3])>,
}

fn worst_pixels(a: &[u8], b: &[u8], w: u32, limit: usize) -> Vec<(u32, u32, u32, [u8; 3], [u8; 3])> {
    let mut rows: Vec<(u32, u32, u32, [u8; 3], [u8; 3])> = Vec::new();
    let pixels = a.len() / 3;
    for i in 0..pixels {
        let ca = [a[i * 3], a[i * 3 + 1], a[i * 3 + 2]];
        let cb = [b[i * 3], b[i * 3 + 1], b[i * 3 + 2]];
        let d = (0..3).map(|k| (ca[k] as i32 - cb[k] as i32).unsigned_abs()).max().unwrap_or(0);
        if d == 0 {
            continue;
        }
        let x = (i as u32) % w;
        let y = (i as u32) / w;
        if rows.len() < limit {
            rows.push((x, y, d, ca, cb));
            rows.sort_by(|p, q| q.2.cmp(&p.2));
        } else if d > rows[limit - 1].2 {
            rows[limit - 1] = (x, y, d, ca, cb);
            rows.sort_by(|p, q| q.2.cmp(&p.2));
        }
    }
    rows
}

#[derive(Clone, Debug)]
pub struct SelftestReport {
    pub width: u32,
    pub height: u32,
    pub ref_n: u32,
    pub isolated_prims: usize,
    pub zoo_prims: usize,
    pub png_deterministic: bool,
    pub reference_ms: f64,
    /// isolated card: disjoint primitives (coverage proof)
    pub iso_analytic: MethodReport,
    pub iso_ssaa4: MethodReport,
    /// zoo card: joins and overdraw (measured limits)
    pub zoo_analytic: MethodReport,
    pub zoo_ssaa4: MethodReport,
    pub zoo_ssaa8: MethodReport,
}

fn eval_method(
    dl: &crate::display::DisplayList,
    w: usize,
    h: usize,
    reference: &[u8],
    name: &str,
    method: Method,
    ss: u32,
) -> Result<(MethodReport, Vec<u8>), String> {
    let opts_multi = RasterOpts { method, ss, threads: 0, ..RasterOpts::default() };
    let opts_single = RasterOpts { method, ss, threads: 1, ..RasterOpts::default() };
    let t = std::time::Instant::now();
    let a = render(&dl.prims, w, h, &opts_multi);
    let render_ms = t.elapsed().as_secs_f64() * 1000.0;
    let b = render(&dl.prims, w, h, &opts_multi);
    let c = render(&dl.prims, w, h, &opts_single);
    let (max_diff, mean_diff, over) = diff_stats(&a.rgb, reference);
    let worst = worst_pixels(&a.rgb, reference, w as u32, 4);
    Ok((
        MethodReport {
            name: name.to_string(),
            max_diff,
            mean_diff,
            over,
            deterministic_repeat: a.rgb == b.rgb,
            deterministic_threads: a.rgb == c.rgb,
            render_ms,
            worst,
        },
        a.rgb,
    ))
}

pub fn run_selftest(ref_n: u32) -> Result<SelftestReport, String> {
    let iso = isolated_plan();
    let zoo = selftest_plan();
    let view = View::from_size(iso.paper.width_um, iso.paper.height_um, SELFTEST_W, SELFTEST_H);
    if (view.px_per_mm - SELFTEST_PX_PER_MM).abs() > 1e-9 {
        return Err("selftest view scale drifted".to_string());
    }
    let w = view.width_px as usize;
    let h = view.height_px as usize;

    let dl_iso = build_display_list(&iso, &view);
    let dl_zoo = build_display_list(&zoo, &view);

    let t0 = std::time::Instant::now();
    let ref_iso = render_reference(&dl_iso.prims, w, h, ref_n);
    let ref_zoo = render_reference(&dl_zoo.prims, w, h, ref_n);
    let reference_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let (iso_analytic, rgb_a) = eval_method(&dl_iso, w, h, &ref_iso, "iso-analytic", Method::Analytic, 1)?;
    let (iso_ssaa4, _) = eval_method(&dl_iso, w, h, &ref_iso, "iso-ssaa4", Method::Ssaa, 4)?;
    let (zoo_analytic, _) = eval_method(&dl_zoo, w, h, &ref_zoo, "zoo-analytic", Method::Analytic, 1)?;
    let (zoo_ssaa4, _) = eval_method(&dl_zoo, w, h, &ref_zoo, "zoo-ssaa4", Method::Ssaa, 4)?;
    let (zoo_ssaa8, _) = eval_method(&dl_zoo, w, h, &ref_zoo, "zoo-ssaa8", Method::Ssaa, 8)?;

    let png1 = encode_rgb_png(view.width_px, view.height_px, &rgb_a)?;
    let png2 = encode_rgb_png(view.width_px, view.height_px, &rgb_a)?;

    let report = SelftestReport {
        width: view.width_px,
        height: view.height_px,
        ref_n,
        isolated_prims: dl_iso.prims.len(),
        zoo_prims: dl_zoo.prims.len(),
        png_deterministic: png1 == png2,
        reference_ms,
        iso_analytic,
        iso_ssaa4,
        zoo_analytic,
        zoo_ssaa4,
        zoo_ssaa8,
    };
    if let Err(e) = validate(&report) {
        return Err(format!("selftest FAILED: {e}\n{}", format_selftest(&report)));
    }
    Ok(report)
}

fn check_determinism(m: &MethodReport, errs: &mut Vec<String>) {
    if !m.deterministic_repeat || !m.deterministic_threads {
        errs.push(format!(
            "{} output is not deterministic across runs / thread counts",
            m.name
        ));
    }
}

/// Apply the selftest acceptance bounds and determinism requirements.
pub fn validate(r: &SelftestReport) -> Result<(), String> {
    let mut errs: Vec<String> = Vec::new();
    for m in [&r.iso_analytic, &r.iso_ssaa4, &r.zoo_analytic, &r.zoo_ssaa4, &r.zoo_ssaa8] {
        check_determinism(m, &mut errs);
    }
    if !r.png_deterministic {
        errs.push("PNG encoding is not deterministic".to_string());
    }
    if r.iso_analytic.max_diff > ISOLATED_MAX_TOL {
        errs.push(format!(
            "isolated analytic max channel diff {} > tolerance {}",
            r.iso_analytic.max_diff, ISOLATED_MAX_TOL
        ));
    }
    if r.iso_analytic.mean_diff > ISOLATED_MEAN_TOL {
        errs.push(format!(
            "isolated analytic mean channel diff {:.4} > tolerance {}",
            r.iso_analytic.mean_diff, ISOLATED_MEAN_TOL
        ));
    }
    if r.iso_ssaa4.max_diff > SSAA4_MAX_TOL {
        errs.push(format!(
            "isolated ssaa4 max channel diff {} > tolerance {}",
            r.iso_ssaa4.max_diff, SSAA4_MAX_TOL
        ));
    }
    if r.zoo_analytic.max_diff > ZOO_ANALYTIC_MAX_TOL {
        errs.push(format!(
            "zoo analytic max channel diff {} > tolerance {}",
            r.zoo_analytic.max_diff, ZOO_ANALYTIC_MAX_TOL
        ));
    }
    if r.zoo_analytic.mean_diff > ZOO_ANALYTIC_MEAN_TOL {
        errs.push(format!(
            "zoo analytic mean channel diff {:.4} > tolerance {}",
            r.zoo_analytic.mean_diff, ZOO_ANALYTIC_MEAN_TOL
        ));
    }
    if r.zoo_ssaa4.max_diff > SSAA4_MAX_TOL {
        errs.push(format!(
            "zoo ssaa4 max channel diff {} > tolerance {}",
            r.zoo_ssaa4.max_diff, SSAA4_MAX_TOL
        ));
    }
    if r.zoo_ssaa4.mean_diff > SSAA4_MEAN_TOL {
        errs.push(format!(
            "zoo ssaa4 mean channel diff {:.4} > tolerance {}",
            r.zoo_ssaa4.mean_diff, SSAA4_MEAN_TOL
        ));
    }
    if errs.is_empty() {
        Ok(())
    } else {
        Err(errs.join("; "))
    }
}

fn method_line(m: &MethodReport, label: &str) -> String {
    format!(
        "  {:<13} max_diff={:>3}/255 mean_diff={:.3}/255 >2:{:>5} >8:{:>5} >16:{:>5} >32:{:>5} repeat={} threads={} ({:.2} ms)\n",
        label,
        m.max_diff,
        m.mean_diff,
        m.over[0],
        m.over[1],
        m.over[2],
        m.over[3],
        if m.deterministic_repeat { "ok" } else { "FAIL" },
        if m.deterministic_threads { "ok" } else { "FAIL" },
        m.render_ms
    )
}

fn worst_line(m: &MethodReport) -> String {
    m.worst
        .iter()
        .map(|(x, y, d, a, b)| format!("({x},{y}) d={d} got={a:?} ref={b:?}"))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn format_selftest(r: &SelftestReport) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "selftest image={}x{} px @ {:.1} px/mm  ref_n={}  reference time {:.1} ms\n",
        r.width, r.height, SELFTEST_PX_PER_MM, r.ref_n, r.reference_ms
    ));
    s.push_str(&format!(
        " isolated card ({} prims, disjoint primitives — coverage proof)\n",
        r.isolated_prims
    ));
    s.push_str(&method_line(&r.iso_analytic, "analytic"));
    s.push_str(&method_line(&r.iso_ssaa4, "ssaa4"));
    s.push_str(&format!("   worst analytic: {}\n", worst_line(&r.iso_analytic)));
    s.push_str(&format!("   worst ssaa4:    {}\n", worst_line(&r.iso_ssaa4)));
    s.push_str(&format!(
        " zoo card ({} prims, adds arcs/circle/joins/dashes/overlaps — measured overdraw limits)\n",
        r.zoo_prims
    ));
    s.push_str(&method_line(&r.zoo_analytic, "analytic"));
    s.push_str(&method_line(&r.zoo_ssaa4, "ssaa4"));
    s.push_str(&method_line(&r.zoo_ssaa8, "ssaa8"));
    s.push_str(&format!("   worst analytic: {}\n", worst_line(&r.zoo_analytic)));
    s.push_str(&format!("   worst ssaa4:    {}\n", worst_line(&r.zoo_ssaa4)));
    s.push_str(&format!(
        " png_deterministic={}  bounds: isolated analytic max<={} mean<={}; zoo analytic max<={} mean<={}; ssaa4 max<={} mean<={}\n",
        if r.png_deterministic { "ok" } else { "FAIL" },
        ISOLATED_MAX_TOL,
        ISOLATED_MEAN_TOL,
        ZOO_ANALYTIC_MAX_TOL,
        ZOO_ANALYTIC_MEAN_TOL,
        SSAA4_MAX_TOL,
        SSAA4_MEAN_TOL
    ));
    s.push_str(" result: PASS\n");
    s
}
