//! Unit tests for the evalkit kernels on small hand-made fixtures.
//!
//! Every expected value below is worked out by hand from the Python code the
//! kernel ports (scripts/design-eval.py at PR #26 head 1147d48); the companion
//! tests/compare.py re-checks the same kernels against the literal Python
//! reference on these and larger fixtures.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{json, Value};

use evalkit::grey::luma_pil;
use evalkit::pngimg;
use evalkit::{dispatch, pngimg::save_l8};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn tmpdir(tag: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "evalkit-test-{}-{}-{}",
        tag,
        std::process::id(),
        n
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn pstr(p: &PathBuf) -> String {
    p.to_string_lossy().to_string()
}

fn save_rgb(path: &PathBuf, w: u32, h: u32, px: &[[u8; 3]]) {
    assert_eq!(px.len(), (w * h) as usize);
    let file = fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().unwrap();
    let mut data = Vec::with_capacity(px.len() * 3);
    for p in px {
        data.extend_from_slice(p);
    }
    wr.write_image_data(&data).unwrap();
    wr.finish().unwrap();
}

fn save_rgba(path: &PathBuf, w: u32, h: u32, px: &[[u8; 4]]) {
    assert_eq!(px.len(), (w * h) as usize);
    let file = fs::File::create(path).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().unwrap();
    let mut data = Vec::with_capacity(px.len() * 4);
    for p in px {
        data.extend_from_slice(p);
    }
    wr.write_image_data(&data).unwrap();
    wr.finish().unwrap();
}

fn save_grey(path: &PathBuf, w: u32, h: u32, px: &[u8]) {
    save_l8(&pstr(path), w, h, px).unwrap();
}

// ---------------------------------------------------------------- png-diff

#[test]
fn png_diff_basic_counts_and_bbox() {
    let dir = tmpdir("pngdiff");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    // 4x3, base (10, 20, 30)
    let base = [10u8, 20, 30];
    let a = vec![base; 12];
    let mut b = a.clone();
    b[0] = [12, 20, 30]; // worst = 2 -> not changed at tol 2
    b[2] = [10, 20, 33]; // worst = 3 -> changed (x=2, y=0)
    b[11] = [7, 20, 30]; // worst = 3 -> changed (x=3, y=2)
    save_rgb(&a_p, 4, 3, &a);
    save_rgb(&b_p, 4, 3, &b);

    let resp = dispatch("png-diff", &json!({"a": pstr(&a_p), "b": pstr(&b_p)})).unwrap();
    assert_eq!(resp["size_mismatch"], json!(false));
    assert_eq!(resp["size_a"], json!([4, 3]));
    assert_eq!(resp["size_b"], json!([4, 3]));
    assert_eq!(resp["changed"], json!(2));
    assert_eq!(resp["total"], json!(12));
    assert_eq!(resp["pct"].as_f64().unwrap(), 100.0 * 2.0 / 12.0);
    assert_eq!(resp["boxes"], json!([[2, 0, 4, 3]]));

    // tol 0: the two +2 pixels also become changes
    let resp0 = dispatch("png-diff", &json!({"a": pstr(&a_p), "b": pstr(&b_p), "tol": 0})).unwrap();
    assert_eq!(resp0["changed"], json!(3));
    assert_eq!(resp0["boxes"], json!([[0, 0, 4, 3]]));
}

#[test]
fn png_diff_exclude_rects_match_pillow_rectangle() {
    let dir = tmpdir("pngdiff-ex");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    let base = [10u8, 20, 30];
    let a = vec![base; 12];
    let mut b = a.clone();
    b[0] = [12, 20, 30]; // (0,0) diff 2
    b[2] = [10, 20, 33]; // (2,0) changed
    b[11] = [7, 20, 30]; // (3,2) changed
    save_rgb(&a_p, 4, 3, &a);
    save_rgb(&b_p, 4, 3, &b);

    // Exclude row 0 (clamped inclusive rect [0,0,3,0]) -> only (3,2) left.
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p), "exclude": [[0, 0, 4, 1]]}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(1));
    assert_eq!(r["boxes"], json!([[3, 2, 4, 3]]));
    assert_eq!(r["pct"].as_f64().unwrap(), 100.0 / 12.0);

    // Negative origin clamped by max(0, int(x0)): [-5,-5,1,1] -> [0,0,0,0] clears (0,0) only.
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p), "exclude": [[-5, -5, 1, 1]]}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(2));

    // Rect reaching past the image: [2,0,40,1] -> [2,0,3,0] clears (2,0).
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p), "exclude": [[2, 0, 40, 1]]}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(1));
    assert_eq!(r["boxes"], json!([[3, 2, 4, 3]]));

    // Exclude everything -> changed 0, boxes [], no diff_out written.
    let diff_out = dir.join("mask.png");
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p),
                "exclude": [[0, 0, 4, 1], [2, 0, 3, 1], [3, 2, 4, 3]],
                "diff_out": pstr(&diff_out)}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(0));
    assert_eq!(r["boxes"], json!([]));
    assert_eq!(r["pct"].as_f64().unwrap(), 0.0);
    assert!(!diff_out.exists(), "diff_out must not be written when changed == 0");

    // Float rect coords are truncated with int(): [0.9, 0.2, 3.7, 1.4] -> [0,0,2,0] clears cols 0..2 of row 0.
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p), "exclude": [[0.9, 0.2, 3.7, 1.4]]}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(1));
    assert_eq!(r["boxes"], json!([[3, 2, 4, 3]]));
}

#[test]
fn png_diff_degenerate_exclude_is_an_error_like_pillow() {
    let dir = tmpdir("pngdiff-deg");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    let a = vec![[1u8, 2, 3]; 4];
    save_rgb(&a_p, 2, 2, &a);
    save_rgb(&b_p, 2, 2, &a);
    // Pillow 12.3.0 ImageDraw.rectangle([0,0,-1,0]) raises ValueError: x1 < x0.
    for rect in [
        json!([[0, 0, 0, 1]]),   // clamped x1 = -1
        json!([[2, 0, 3, 1]]),   // clamped x0 = 2 > x1 = 1
        json!([[0, 2, 1, 3]]),   // clamped y0 = 2 > y1 = 1
        json!([[3, 3, 1, 1]]),   // inverted input
    ] {
        let err = dispatch(
            "png-diff",
            &json!({"a": pstr(&a_p), "b": pstr(&b_p), "exclude": rect}),
        )
        .unwrap_err();
        assert!(err.contains("ValueError"), "unexpected error: {}", err);
    }
}

#[test]
fn png_diff_size_mismatch() {
    let dir = tmpdir("pngdiff-mm");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    save_rgb(&a_p, 4, 3, &vec![[1u8, 2, 3]; 12]);
    save_rgb(&b_p, 3, 3, &vec![[1u8, 2, 3]; 9]);
    let r = dispatch("png-diff", &json!({"a": pstr(&a_p), "b": pstr(&b_p)})).unwrap();
    assert_eq!(
        r,
        json!({
            "size_mismatch": true,
            "size_a": [4, 3],
            "size_b": [3, 3],
            "changed": -1,
            "total": -1,
            "pct": 100.0,
            "boxes": [[4, 3], [3, 3]],
        })
    );
}

#[test]
fn png_diff_writes_mask_png_like_pillow_mask_save() {
    let dir = tmpdir("pngdiff-out");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    let a = vec![[10u8, 20, 30]; 12];
    let mut b = a.clone();
    b[1] = [10, 20, 31]; // (1,0) worst 1 -> unchanged at tol 2
    b[5] = [10, 20, 33]; // (1,1) changed
    b[10] = [0, 0, 0];   // (2,2) changed
    save_rgb(&a_p, 4, 3, &a);
    save_rgb(&b_p, 4, 3, &b);
    let diff_out = dir.join("mask.png");
    let r = dispatch(
        "png-diff",
        &json!({"a": pstr(&a_p), "b": pstr(&b_p), "diff_out": pstr(&diff_out)}),
    )
    .unwrap();
    assert_eq!(r["changed"], json!(2));
    let (w, h, pixels) = pngimg::read_l8(&pstr(&diff_out)).unwrap();
    assert_eq!((w, h), (4, 3));
    let mut expected = vec![0u8; 12];
    expected[1 * 4 + 1] = 255;
    expected[2 * 4 + 2] = 255;
    assert_eq!(pixels, expected);
}

#[test]
fn png_diff_alpha_dropped_and_palette_expanded_and_grey_replicated() {
    let dir = tmpdir("pngdiff-modes");
    // RGBA: same RGB, differing alpha -> convert('RGB') identical -> changed 0.
    let rgba1 = dir.join("rgba1.png");
    let rgba2 = dir.join("rgba2.png");
    let px1 = vec![[1u8, 2, 3, 255], [250, 251, 252, 255]];
    let px2 = vec![[1u8, 2, 3, 0], [250, 251, 252, 128]];
    save_rgba(&rgba1, 2, 1, &px1);
    save_rgba(&rgba2, 2, 1, &px2);
    let r = dispatch("png-diff", &json!({"a": pstr(&rgba1), "b": pstr(&rgba2)})).unwrap();
    assert_eq!(r["changed"], json!(0));

    // Palette PNG with tRNS vs the equivalent RGB PNG.
    let pal = dir.join("pal.png");
    let rgb = dir.join("rgb.png");
    {
        let file = fs::File::create(&pal).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 2, 1);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_palette(vec![10u8, 20, 30, 200, 100, 50]);
        enc.set_trns(vec![0u8, 128]);
        let mut wr = enc.write_header().unwrap();
        wr.write_image_data(&[0u8, 1]).unwrap();
        wr.finish().unwrap();
    }
    save_rgb(&rgb, 2, 1, &[[10, 20, 30], [200, 100, 50]]);
    let r = dispatch("png-diff", &json!({"a": pstr(&pal), "b": pstr(&rgb)})).unwrap();
    assert_eq!(r["size_mismatch"], json!(false));
    assert_eq!(r["changed"], json!(0), "palette RGB values must survive tRNS");

    // Greyscale L vs replicated RGB.
    let l_p = dir.join("l.png");
    save_grey(&l_p, 3, 1, &[10, 200, 255]);
    let rgb3 = dir.join("rgb3.png");
    save_rgb(&rgb3, 3, 1, &[[10, 10, 10], [200, 200, 200], [255, 255, 255]]);
    let r = dispatch("png-diff", &json!({"a": pstr(&l_p), "b": pstr(&rgb3)})).unwrap();
    assert_eq!(r["changed"], json!(0));
}

#[test]
fn png_diff_rejects_16_bit_png() {
    // Hand-built 16-bit RGB PNG: 1x1 pixel (0x0102, 0x0304, 0x0506).
    let dir = tmpdir("pngdiff-16");
    let p = dir.join("rgb16.png");
    // Build with the png crate: 16-bit RGB.
    {
        let file = fs::File::create(&p).unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 1, 1);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Sixteen);
        let mut wr = enc.write_header().unwrap();
        wr.write_image_data(&[1u8, 2, 3, 4, 5, 6]).unwrap();
        wr.finish().unwrap();
    }
    let q = dir.join("q.png");
    save_rgb(&q, 1, 1, &[[1, 3, 5]]);
    let err = dispatch("png-diff", &json!({"a": pstr(&p), "b": pstr(&q)})).unwrap_err();
    assert!(err.contains("bit depth"), "unexpected error: {}", err);
}

// ---------------------------------------------------------- highlight-count

fn highlight_fixture(dir: &PathBuf) -> (PathBuf, PathBuf) {
    // 12 x 10 grid, field (241, 238, 231), want (100, 100, 100), edge ink (0, 0, 0).
    // span = (100, 100, 100), denom = 30000; cov(c) = (300 - r - g - b) / 300;
    // expected = want * (1 - cov) = 100 * (1 - cov).
    let field = [241u8, 238, 231];
    let want = [100u8, 100, 100];
    let w = 12usize;
    let h = 10usize;
    let mut s1 = vec![field; w * h];

    let set = |img: &mut Vec<[u8; 3]>, x: usize, y: usize, c: [u8; 3]| {
        img[y * w + x] = c;
    };
    // Mask hits (6 pixels):
    set(&mut s1, 3, 3, want);            // exact want
    set(&mut s1, 4, 3, want);            // exact want
    set(&mut s1, 3, 4, [50, 50, 50]);    // cov 0.5, expected 50 -> hit
    set(&mut s1, 4, 4, [0, 0, 0]);       // cov 1.0, expected 0 -> hit
    set(&mut s1, 5, 4, [2, 2, 2]);       // cov 0.98, expected 2 -> hit
    set(&mut s1, 2, 2, [52, 52, 52]);    // cov 0.48, expected 52 -> hit
    // Near misses (not mask):
    set(&mut s1, 6, 4, [97, 97, 97]);    // cov 0.03 < 0.15 -> no
    set(&mut s1, 3, 2, [98, 98, 98]);    // max diff 2, not equal -> no
    set(&mut s1, 4, 2, [100, 100, 103]); // cov -0.01 -> no
    set(&mut s1, 8, 6, [60, 45, 45]);    // cov 0.5 but |60 - 50| = 10 > 4 -> no
    set(&mut s1, 10, 1, want);           // inside excluded rect -> not mask

    let mut s5 = s1.clone();
    // Differing pixels inside the viewport [1,1,11,9], not excluded ([9,1,11,3]):
    set(&mut s5, 3, 3, [9, 9, 9]);       // mask pixel itself -> near 1 -> inside
    set(&mut s5, 2, 3, [9, 9, 9]);       // dist 1 from (3,3) -> inside
    set(&mut s5, 2, 2, [9, 9, 9]);       // (2,2) is mask -> inside
    set(&mut s5, 6, 5, [9, 9, 9]);       // dist 1 from (5,4) -> inside
    set(&mut s5, 6, 3, [9, 9, 9]);       // dist 1 from (5,4) -> inside
    set(&mut s5, 5, 6, [9, 9, 9]);       // dist 2 from (5,4) -> neither
    set(&mut s5, 5, 1, [9, 9, 9]);       // dist 2 -> neither
    set(&mut s5, 7, 2, [9, 9, 9]);       // dist 2 -> neither
    set(&mut s5, 1, 5, [9, 9, 9]);       // dist 2 -> neither
    set(&mut s5, 1, 8, [1, 2, 3]);       // dist 4 -> outside
    set(&mut s5, 10, 8, [1, 2, 3]);      // dist 5 -> outside
    set(&mut s5, 6, 8, [1, 2, 3]);       // dist 4 -> outside
    set(&mut s5, 8, 5, [1, 2, 3]);       // dist 3 -> outside
    set(&mut s5, 7, 7, [1, 2, 3]);       // dist 3 -> outside
    set(&mut s5, 9, 7, [1, 2, 3]);       // dist 4 -> outside
    // Excluded / out of viewport changes must be ignored:
    set(&mut s5, 10, 1, [1, 2, 3]);      // inside excluded rect [9,1,11,3]
    set(&mut s5, 0, 5, [1, 2, 3]);       // x=0 outside viewport
    set(&mut s5, 6, 0, [1, 2, 3]);       // y=0 outside viewport
    set(&mut s5, 11, 5, [1, 2, 3]);      // x=11 outside viewport

    let a_p = dir.join("s1.png");
    let b_p = dir.join("s5.png");
    save_rgb(&a_p, w as u32, h as u32, &s1);
    save_rgb(&b_p, w as u32, h as u32, &s5);
    (a_p, b_p)
}

#[test]
fn highlight_count_exact_counts() {
    let dir = tmpdir("hl");
    let (a_p, b_p) = highlight_fixture(&dir);
    let r = dispatch(
        "highlight-count",
        &json!({
            "a": pstr(&a_p), "b": pstr(&b_p),
            "want": [100, 100, 100], "edge_ink": [0, 0, 0],
            "viewport": [1, 1, 11, 9], "excluded": [[9, 1, 11, 3]],
        }),
    )
    .unwrap();
    assert_eq!(r["mask_px"], json!(6));
    assert_eq!(r["differing"], json!(15));
    assert_eq!(r["inside_colour_mask_plus1"], json!(5));
    assert_eq!(r["outside_mask_plus2"], json!(6));
    assert_eq!(r["inside_share"].as_f64().unwrap(), 100.0 * 5.0 / 15.0);
    assert_eq!(r["size_mismatch"], json!(false));
}

#[test]
fn highlight_count_excluded_rects_alias_and_zero_diff() {
    let dir = tmpdir("hl2");
    let (a_p, b_p) = highlight_fixture(&dir);
    // excluded_rects is accepted when `excluded` is absent; identical answer.
    let r = dispatch(
        "highlight-count",
        &json!({
            "a": pstr(&a_p), "b": pstr(&b_p),
            "want": [100, 100, 100], "edge_ink": [0, 0, 0],
            "viewport": [1, 1, 11, 9], "excluded_rects": [[9, 1, 11, 3]],
        }),
    )
    .unwrap();
    assert_eq!(r["mask_px"], json!(6));
    assert_eq!(r["differing"], json!(15));
    assert_eq!(r["inside_colour_mask_plus1"], json!(5));
    assert_eq!(r["outside_mask_plus2"], json!(6));

    // Same image on both sides: no differing pixels, inside_share 0.0.
    let r = dispatch(
        "highlight-count",
        &json!({
            "a": pstr(&a_p), "b": pstr(&a_p),
            "want": [100, 100, 100], "edge_ink": [0, 0, 0],
            "viewport": [1, 1, 11, 9], "excluded": [[9, 1, 11, 3]],
        }),
    )
    .unwrap();
    assert_eq!(r["mask_px"], json!(6));
    assert_eq!(r["differing"], json!(0));
    assert_eq!(r["inside_colour_mask_plus1"], json!(0));
    assert_eq!(r["outside_mask_plus2"], json!(0));
    assert_eq!(r["inside_share"].as_f64().unwrap(), 0.0);
}

#[test]
fn highlight_count_size_mismatch_returns_zero_defaults() {
    let dir = tmpdir("hl-mm");
    let a_p = dir.join("a.png");
    let b_p = dir.join("b.png");
    save_rgb(&a_p, 3, 2, &vec![[1u8, 2, 3]; 6]);
    save_rgb(&b_p, 3, 3, &vec![[1u8, 2, 3]; 9]);
    let r = dispatch(
        "highlight-count",
        &json!({
            "a": pstr(&a_p), "b": pstr(&b_p),
            "want": [1, 2, 3], "edge_ink": [0, 0, 0],
            "viewport": [0, 0, 3, 2], "excluded": [],
        }),
    )
    .unwrap();
    assert_eq!(r["size_mismatch"], json!(true));
    assert_eq!(r["mask_px"], json!(0));
    assert_eq!(r["differing"], json!(0));
    assert_eq!(r["inside_share"].as_f64().unwrap(), 0.0);
}

// ----------------------------------------------------------- palette-counts

#[test]
fn palette_counts_painted_magenta_and_tolerance() {
    let dir = tmpdir("pal");
    let w = 6usize;
    let h = 3usize;
    let mut img = vec![[10u8, 10, 10]; w * h];
    let mut set = |x: usize, y: usize, c: [u8; 3]| {
        img[y * w + x] = c;
    };
    set(0, 0, [78, 121, 167]);   // outside crop (viewport starts at x=1)
    set(1, 0, [79, 123, 165]);   // +1,+2,-2 -> m1
    set(2, 0, [78, 121, 170]);   // +3 blue -> no material
    set(3, 0, [255, 0, 255]);    // painted by exclusion
    set(4, 0, [254, 1, 254]);    // painted by exclusion
    set(5, 0, [9, 9, 9]);        // no match
    set(1, 1, [10, 10, 10]);     // no match (m3's final want is [1,2,3])
    set(1, 2, [78, 121, 167]);   // m1
    set(2, 2, [100, 100, 100]);  // no match (m3 duplicate id kept last rgb)
    set(3, 2, [100, 100, 100]);
    set(4, 2, [100, 100, 100]);
    set(5, 2, [253, 0, 255]);    // within 2 of m2 and m4
    let png = dir.join("pal.png");
    save_rgb(&png, w as u32, h as u32, &img);

    let req = json!({
        "png": pstr(&png),
        "viewport": [1, 0, 6, 3],
        "exclusions": [[3, 0, 5, 1]],
        "materials": [
            ["m1", 78, 121, 167],
            ["m2", 254, 1, 254],
            ["m3", 100, 100, 100],
            ["m3", 1, 2, 3],
            ["m4", 255, 0, 255],
        ],
    });
    let r = dispatch("palette-counts", &req).unwrap();
    assert_eq!(
        r["counts"],
        json!({"m1": 2, "m2": 3, "m3": 0, "m4": 3}),
        "counts: {}",
        r
    );

    // Without exclusions: (3,0) and (4,0) keep their own colours; m4 gains (4,0)
    // because (254,1,254) is within +/-2 of (255,0,255); m2 already matched both.
    let mut req2 = req.clone();
    req2["exclusions"] = json!([]);
    let r2 = dispatch("palette-counts", &req2).unwrap();
    assert_eq!(r2["counts"], json!({"m1": 2, "m2": 3, "m3": 0, "m4": 3}));

    // Inverted exclusion rect that is valid in the original image but inverted
    // after crop clamping: Pillow raises ValueError -> evalkit errors.
    let req3 = json!({
        "png": pstr(&png),
        "viewport": [1, 0, 6, 3],
        "exclusions": [[0, 0, 1, 1]],
        "materials": [["m1", 78, 121, 167]],
    });
    let err = dispatch("palette-counts", &req3).unwrap_err();
    assert!(err.contains("ValueError"), "unexpected error: {}", err);
}

#[test]
fn palette_counts_duplicate_material_id_last_rgb_wins() {
    let dir = tmpdir("pal-dup");
    let png = dir.join("p.png");
    save_rgb(&png, 2, 1, &[[5, 5, 5], [200, 200, 200]]);
    let r = dispatch(
        "palette-counts",
        &json!({
            "png": pstr(&png),
            "viewport": [0, 0, 2, 1],
            "exclusions": [],
            "materials": [["a", 1, 1, 1], ["a", 200, 200, 200]],
        }),
    )
    .unwrap();
    assert_eq!(r["counts"], json!({"a": 1}));
}

// ------------------------------------------------------------ grey-indicator

#[test]
fn grey_indicator_count_and_luma_values() {
    let dir = tmpdir("grey");
    let want = [47u8, 127, 209];
    let px: Vec<[u8; 3]> = vec![
        [47, 127, 209],   // exact -> counted
        [53, 121, 209],   // +6,-6,0 -> counted (tol 6)
        [40, 127, 215],   // -7,0,+6 -> 7 > 6 -> not counted
        [47, 127, 202],   // -7 -> not counted
        [0, 0, 0],
        [255, 255, 255],
        [1, 2, 3],
        [241, 238, 231],
    ];
    let png = dir.join("g.png");
    save_rgb(&png, 8, 1, &px);
    let grey_out = dir.join("g.out.png");
    let r = dispatch(
        "grey-indicator",
        &json!({"png": pstr(&png), "want": want, "grey_out": pstr(&grey_out)}),
    )
    .unwrap();
    assert_eq!(r["count"], json!(2));
    assert_eq!(r["grey_written"], json!(true));
    let (w, h, data) = pngimg::read_l8(&pstr(&grey_out)).unwrap();
    assert_eq!((w, h), (8, 1));
    let expected: Vec<u8> = px.iter().map(|c| luma_pil(c[0], c[1], c[2])).collect();
    assert_eq!(data, expected);
    // Pillow 12.3.0 formula spot checks.
    assert_eq!(luma_pil(0, 0, 0), 0);
    assert_eq!(luma_pil(255, 255, 255), 255);
    assert_eq!(luma_pil(47, 127, 209), 112);
    assert_eq!(luma_pil(1, 2, 3), 2);

    // Without grey_out nothing is written.
    let r = dispatch("grey-indicator", &json!({"png": pstr(&png), "want": want})).unwrap();
    assert_eq!(r["count"], json!(2));
    assert_eq!(r["grey_written"], json!(false));
}

// ------------------------------------------------------------------ text-ink

#[test]
fn text_ink_counts_thresholds_and_padding() {
    let dir = tmpdir("ink");
    let bg = [241u8, 238, 231];
    let col = [27u8, 34, 42];
    let w = 8usize;
    let mut img = vec![bg; w * 4];
    img[0] = [0, 0, 0];          // ink
    img[3] = [225, 238, 231];    // |bg| == 16 -> not ink
    img[4] = [224, 238, 231];    // |bg| == 17 -> ink
    img[5] = col;                // |col| == 0 -> not ink
    img[6] = [43, 34, 42];       // |col| == 16 -> not ink
    img[7] = [44, 34, 42];       // |col| == 17 and |bg| large -> ink
    let png = dir.join("t.png");
    save_rgb(&png, w as u32, 4, &img);
    let resp = dispatch(
        "text-ink",
        &json!({
            "png": pstr(&png),
            "items": [
                {"id": "row0", "x0": 0, "y0": 0, "x1": 8, "y1": 1, "bg": bg, "col": col},
                {"id": "cols2-5", "x0": 2, "y0": 0, "x1": 6, "y1": 1, "bg": bg, "col": col},
                {"id": "empty", "x0": 3, "y0": 0, "x1": 3, "y1": 1, "bg": bg, "col": col},
                {"id": "inverted", "x0": 5, "y0": 0, "x1": 2, "y1": 1, "bg": bg, "col": col},
                {"id": "pad-right", "x0": 8, "y0": 0, "x1": 10, "y1": 1, "bg": bg, "col": col},
                {"id": "whole", "x0": 0, "y0": 0, "x1": 8, "y1": 4, "bg": bg, "col": col},
            ],
        }),
    )
    .unwrap();
    assert_eq!(
        resp["ink"],
        json!({
            "row0": 3,
            "cols2-5": 1,
            "empty": 0,
            "inverted": 0,
            "pad-right": 2,
            "whole": 3,
        })
    );
}

// ------------------------------------------------------------ svg-colour-scan

#[test]
fn svg_colour_scan_matches_python_regex_semantics() {
    let dir = tmpdir("svg");
    let f1 = dir.join("a.svg");
    fs::write(
        &f1,
        "<svg xmlns=\"http://www.w3.org/2000/svg\">\n\
         <rect fill=\"#1b222a\" stroke=\"#4B5560\" stroke-width=\"1\"/>\n\
         <g data-fill=\"#AABBCC\" fill-colour=\"#123456\" xfill=\"#00ff88\"/>\n\
         <line stroke=\"#abcdef\" stroke=\"#ABCDEF\"/>\n\
         <text fill=\"#ABCDEFDD\" stroke=\"#12345\" fill=\"#1234567\" stroke=\"#123456\"/>\n\
         fill=\"fill=\"#112233\" <use stroke=\"#112233\" />\n\
         <rect fill=\"#aAbBcC\"/><rect fill=\"x#AABBCC\"/>\n\
         </svg>\n",
    )
    .unwrap();
    let f2 = dir.join("b.svg");
    fs::write(
        &f2,
        "<svg>\r\n<polygon fill=\"#4E79A7\" stroke=\"#FFFFFF\"/>\r\n\
         <path stroke=\"#ffffff\" stroke=\"#FFFFFF\"/>\r\n</svg>\r\n",
    )
    .unwrap();
    let r = dispatch(
        "svg-colour-scan",
        &json!({"files": [pstr(&f1), pstr(&f2)]}),
    )
    .unwrap();
    assert_eq!(
        r["fill_colours"],
        json!(["#00FF88", "#112233", "#1B222A", "#4E79A7", "#AABBCC"])
    );
    assert_eq!(
        r["stroke_counts"],
        json!({"#4B5560": 1, "#ABCDEF": 2, "#123456": 1, "#112233": 1, "#FFFFFF": 3})
    );
    // Single file: only its own colours.
    let r1 = dispatch("svg-colour-scan", &json!({"files": [pstr(&f1)]})).unwrap();
    assert_eq!(r1["fill_colours"], json!(["#00FF88", "#112233", "#1B222A", "#AABBCC"]));
    assert_eq!(
        r1["stroke_counts"],
        json!({"#4B5560": 1, "#ABCDEF": 2, "#123456": 1, "#112233": 1})
    );
    // Missing file is an error.
    let err = dispatch(
        "svg-colour-scan",
        &json!({"files": [pstr(&dir.join("nope.svg"))]}),
    )
    .unwrap_err();
    assert!(err.contains("cannot read"), "unexpected error: {}", err);
}

// ------------------------------------------------------------------- errors

#[test]
fn unknown_subcommand_and_missing_fields_error() {
    let err = dispatch("no-such-kernel", &json!({})).unwrap_err();
    assert!(err.contains("unknown subcommand"), "unexpected error: {}", err);
    let err = dispatch("png-diff", &json!({"a": "x.png"})).unwrap_err();
    assert!(err.contains("missing required field 'b'"), "unexpected error: {}", err);
    let err = dispatch("png-diff", &json!({"a": "definitely-missing.png", "b": "y.png"})).unwrap_err();
    assert!(err.contains("cannot open PNG"), "unexpected error: {}", err);
    let _: Value = dispatch("svg-colour-scan", &json!({"files": []})).unwrap();
}
