//! Study 04 — nominal study in the manner of Le Corbusier.
//!
//! Original authored geometry: a free plan on a 30 mm pilotis grid (3.0 m
//! bays implied at 1:100). A single enclosed service pod (bath and kitchen)
//! sits in the north-west corner; everything else is open floor shaped by
//! columns, a curved screen wall, horizontal ribbon openings in the south,
//! north and east slab edges, and a straight ramp climbing north to an
//! outlined roof terrace. A rectangular reflecting pool lies south-east.
//! Original — not any real villa.

use crate::draft::*;
use crate::sheet::Sheet;

const NOTES: [&str; 6] = [
    "Free plan: columns on a 30 mm grid.",
    "Pilotis grid = 3.0 m bays implied.",
    "Service pod is the only enclosed cell.",
    "Curved screen divides salon and dining.",
    "Ramp climbs to the roof-terrace outline.",
    "All layers share one default style.",
];

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("lecorbusier-free-plan-ramp");

    // ------------------------------------------------------------- walls ---
    // Service pod envelope in the north-west corner of the slab (x 44..97.6,
    // y 132..230), flush with the slab's west and north edges.
    s.rect("walls", 44.0, 132.0, 46.6, 227.4);
    s.rect("walls", 44.0, 227.4, 97.6, 230.0);

    // Pilotis: 9 x 5 grid of 2.2 mm square columns, 30 mm bays.
    let xs = [64.0, 94.0, 124.0, 154.0, 184.0, 214.0, 244.0, 274.0, 304.0];
    let rows = [106.0, 136.0, 166.0, 196.0, 226.0];
    for &x in &xs {
        for &y in &rows {
            s.rect("walls", x - 1.1, y - 1.1, x + 1.1, y + 1.1);
        }
    }

    // Roof terrace outline above the north edge: parapet, stair bulkhead.
    s.rect("walls", 100.0, 234.0, 300.0, 252.0);
    s.rect("walls", 124.0, 234.0, 148.0, 248.0);
    for y in [237.5, 241.0, 244.5] {
        s.line("walls", (126.0, y), (146.0, y));
    }

    // -------------------------------------------------------- partitions ---
    // Pod internal partitions (1.6 mm): east partition with kitchen door at
    // y 190..202, south partition with bath door at x 72..84, middle wall.
    s.rect("partitions", 96.0, 132.0, 97.6, 190.0);
    s.rect("partitions", 96.0, 202.0, 97.6, 227.4);
    s.rect("partitions", 46.6, 132.0, 72.0, 133.6);
    s.rect("partitions", 84.0, 132.0, 96.0, 133.6);
    s.rect("partitions", 46.6, 176.2, 96.0, 177.8);

    // Curved screen wall: C-shaped, centre (218, 158), radii 53.4 / 56,
    // opening east, with radial end caps.
    s.arc_band("partitions", (218.0, 158.0), 53.4, 56.0, 105.0, 150.0);

    // Ramp: straight run x 283..301 from y 100 to 222.
    s.line("partitions", (283.0, 100.0), (283.0, 222.0));
    s.line("partitions", (301.0, 100.0), (301.0, 222.0));
    s.line("partitions", (283.0, 100.0), (301.0, 100.0));
    s.line("partitions", (283.0, 222.0), (301.0, 222.0));
    for i in 0..14 {
        let y = 142.0 + i as f64 * 5.8;
        s.line("partitions", (283.0, y), (301.0, y));
    }
    s.line("partitions", (292.0, 104.0), (292.0, 215.0));
    s.line("partitions", (292.0, 215.0), (290.2, 211.6));
    s.line("partitions", (292.0, 215.0), (293.8, 211.6));

    // ---------------------------------------------------------- openings ---
    // Slab edge segments not covered by pod walls.
    s.line("openings", (44.0, 92.0), (316.0, 92.0));
    s.line("openings", (316.0, 92.0), (316.0, 230.0));
    s.line("openings", (97.6, 230.0), (316.0, 230.0));
    s.line("openings", (44.0, 92.0), (44.0, 104.0));
    s.line("openings", (44.0, 116.0), (44.0, 132.0));
    // Entry door in the west edge.
    door_v(&mut s, 104.0, 116.0, 44.0, true);
    // Pod doors.
    door_h(&mut s, 72.0, 84.0, 132.8, true); // bath
    door_v(&mut s, 190.0, 202.0, 96.8, true); // kitchen -> salon
    // Ribbon openings: a parallel glazing line plus evenly spaced mullions.
    // South ribbon x 100..286 at y = 94.8.
    s.line("openings", (100.0, 94.8), (286.0, 94.8));
    for i in 0..=12 {
        let x = 100.0 + i as f64 * 15.5;
        s.line("openings", (x, 92.0), (x, 94.8));
    }
    // North ribbon x 104..280 at y = 227.2.
    s.line("openings", (104.0, 227.2), (280.0, 227.2));
    for i in 0..=11 {
        let x = 104.0 + i as f64 * 16.0;
        s.line("openings", (x, 227.2), (x, 230.0));
    }
    // East ribbon y 120..204 at x = 313.2.
    s.line("openings", (313.2, 120.0), (313.2, 204.0));
    for i in 0..=7 {
        let y = 120.0 + i as f64 * 12.0;
        s.line("openings", (313.2, y), (316.0, y));
    }

    // ------------------------------------------------------------- water ---
    // Reflecting pool south-east of the slab.
    s.rect("water", 228.0, 64.0, 300.0, 82.0);
    s.rect("water", 231.0, 66.5, 297.0, 79.5);
    for (i, y) in [68.6, 70.8, 73.0, 75.2, 77.2].iter().enumerate() {
        let (a, b) = if i % 2 == 0 {
            (262.0, 282.0)
        } else {
            (270.0, 290.0)
        };
        s.line("water", (a, *y), (b, *y));
    }

    // --------------------------------------------------------- furniture ---
    // Bath: basin, tub, WC block.
    s.circle("furniture", (56.0, 166.0), 3.0);
    s.circle("furniture", (56.0, 166.0), 1.5);
    s.rect("furniture", 78.0, 148.0, 92.0, 172.0);
    s.rect("furniture", 49.0, 146.0, 55.0, 156.0);
    // Kitchen: west counter, round table.
    s.rect("furniture", 47.5, 184.0, 53.5, 216.0);
    s.circle("furniture", (80.0, 208.0), 4.5);
    // Dining table and six chairs, set in the bay between four pilotis.
    s.rect("furniture", 217.0, 176.0, 241.0, 186.0);
    for x in [223.0, 229.0, 235.0] {
        s.circle("furniture", (x, 173.4), 1.8);
        s.circle("furniture", (x, 188.6), 1.8);
    }

    // -------------------------------------------------------------- grid ---
    // Setting-out: plus ticks at every pilotis centre and bubble markers.
    for &x in &xs {
        for &y in &rows {
            s.line("grid", (x - 1.6, y), (x + 1.6, y));
            s.line("grid", (x, y - 1.6), (x, y + 1.6));
        }
    }
    for (i, &x) in xs.iter().enumerate() {
        let label = char::from(b'A' + i as u8).to_string();
        s.line("grid", (x, 254.5), (x, 260.4));
        bubble(&mut s, (x, 264.2), 3.8, &label, 2.7);
    }
    for (i, &y) in rows.iter().enumerate() {
        s.line("grid", (317.5, y), (326.4, y));
        bubble(&mut s, (330.2, y), 3.8, &(i + 1).to_string(), 2.7);
    }

    // ------------------------------------------------------------- notes ---
    s.text_c("notes", (68.0, 205.0), 2.6, "KITCHEN");
    s.text_c("notes", (66.0, 156.0), 2.5, "BATH");
    s.text_c("notes", (70.0, 123.0), 2.6, "ENTRY HALL");
    s.text("notes", (24.5, 114.8), 2.4, "ENTRY");
    arrow(&mut s, "notes", (26.0, 110.0), (40.0, 110.0), 2.2);
    s.text_c("notes", (122.0, 172.0), 3.4, "SALON");
    s.text("notes", (222.0, 219.2), 2.2, "CURVED SCREEN");
    s.line("notes", (226.0, 217.9), (219.2, 214.5));
    s.text_c("notes", (229.0, 164.4), 2.8, "DINING");
    s.text_rot("notes", (290.2, 110.0), 2.3, 90.0, "RAMP TO ROOF TERRACE");
    s.text("notes", (154.0, 244.5), 2.4, "ROOF TERRACE ABOVE — PARAPET OUTLINE");
    s.text("notes", (154.0, 239.0), 2.1, "STAIR BULKHEAD");
    s.text("notes", (233.5, 71.3), 2.4, "REFLECTING POOL");
    // North arrow, top-left.
    arrow(&mut s, "notes", (26.0, 246.0), (26.0, 260.0), 2.6);
    s.text_c("notes", (26.0, 265.0), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "04",
        slug: "lecorbusier-free-plan-ramp",
        architect: "Le Corbusier",
        short: "Le Corbusier",
        theme: "FREE PLAN · PILOTIS GRID · RAMP · CURVED SCREEN · RIBBON OPENINGS · ROOF TERRACE",
        notes: &notes,
    };
    s.finish(&meta, derived.unwrap_or(0))
}
