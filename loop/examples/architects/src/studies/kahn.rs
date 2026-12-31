//! Study 03 — nominal study in the manner of Louis Kahn.
//!
//! Original authored geometry: a square thick-wall plan (130 mm clear inside
//! a 150 mm square, so the wall reads 10 mm = 1.0 m implied at 1:100). Four
//! 36 mm servant corner towers (stair, WC/shaft, coat, tea) pin the corners
//! and project into the central room bay. Connecting walls carry deep
//! circular openings set in square reveals on all four axes. A reflecting
//! pool lies east of the east opening. Original — not any real building.

use crate::draft::*;
use crate::sheet::Sheet;

const NOTES: [&str; 6] = [
    "Thick square wall, four corner towers.",
    "Servant towers: stair, WC, coat, tea.",
    "Circular openings sit in square reveals.",
    "Central room bay with four piers.",
    "Thick walls are 10 mm paper (1.0 m implied).",
    "All layers share one default style.",
];

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("kahn-served-servant-square");

    // ------------------------------------------------------------- walls ---
    // Four connecting thick walls (10 mm) between the corner towers, each
    // broken by a deep circular opening of radius 6 in a 12 mm square reveal.
    // West wall, x 112..122, y 122..212, opening centre (117, 167).
    s.rect("walls", 112.0, 122.0, 122.0, 161.0);
    s.rect("walls", 112.0, 173.0, 122.0, 212.0);
    s.circle("walls", (117.0, 167.0), 6.0);
    // East wall, x 252..262.
    s.rect("walls", 252.0, 122.0, 262.0, 161.0);
    s.rect("walls", 252.0, 173.0, 262.0, 212.0);
    s.circle("walls", (257.0, 167.0), 6.0);
    // North wall, y 232..242, x 142..232, opening centre (187, 237).
    s.rect("walls", 142.0, 232.0, 181.0, 242.0);
    s.rect("walls", 193.0, 232.0, 232.0, 242.0);
    s.circle("walls", (187.0, 237.0), 6.0);
    // South wall, y 92..102.
    s.rect("walls", 142.0, 92.0, 181.0, 102.0);
    s.rect("walls", 193.0, 92.0, 232.0, 102.0);
    s.circle("walls", (187.0, 97.0), 6.0);

    // Four servant corner towers, 36 x 36 outer, 26 x 26 inner, 5 mm walls.
    // NW tower (stair): 106..142 x 212..248. Door on south face x 120..130.
    s.rect("walls", 106.0, 212.0, 120.0, 217.0);
    s.rect("walls", 130.0, 212.0, 142.0, 217.0);
    s.rect("walls", 106.0, 243.0, 120.0, 248.0);
    s.rect("walls", 130.0, 243.0, 142.0, 248.0);
    s.rect("walls", 106.0, 217.0, 111.0, 243.0);
    s.rect("walls", 137.0, 217.0, 142.0, 243.0);
    // NE tower (WC / shaft): 232..268 x 212..248. Door on west face y 224..234.
    s.rect("walls", 232.0, 212.0, 268.0, 217.0);
    s.rect("walls", 232.0, 243.0, 268.0, 248.0);
    s.rect("walls", 232.0, 217.0, 237.0, 224.0);
    s.rect("walls", 232.0, 234.0, 237.0, 243.0);
    s.rect("walls", 263.0, 217.0, 268.0, 224.0);
    s.rect("walls", 263.0, 234.0, 268.0, 243.0);
    // SW tower (coat): 106..142 x 86..122. Door on north face x 120..130.
    s.rect("walls", 106.0, 86.0, 142.0, 91.0);
    s.rect("walls", 106.0, 117.0, 120.0, 122.0);
    s.rect("walls", 130.0, 117.0, 142.0, 122.0);
    s.rect("walls", 106.0, 91.0, 111.0, 100.0);
    s.rect("walls", 106.0, 110.0, 111.0, 117.0);
    s.rect("walls", 137.0, 91.0, 142.0, 117.0);
    // SE tower (tea): 232..268 x 86..122. Door on west face y 100..110.
    s.rect("walls", 232.0, 86.0, 244.0, 91.0);
    s.rect("walls", 254.0, 86.0, 268.0, 91.0);
    s.rect("walls", 232.0, 117.0, 268.0, 122.0);
    s.rect("walls", 232.0, 91.0, 237.0, 100.0);
    s.rect("walls", 232.0, 110.0, 237.0, 117.0);
    s.rect("walls", 263.0, 91.0, 268.0, 117.0);

    // Four columns marking the central room bay.
    for c in [(159.0, 139.0), (215.0, 139.0), (159.0, 195.0), (215.0, 195.0)] {
        s.circle("walls", c, 2.6);
    }

    // -------------------------------------------------------- partitions ---
    // Circular floor inlay of the central bay (two concentric rings and ticks).
    let bay = (187.0, 167.0);
    s.circle("partitions", bay, 26.0);
    s.circle("partitions", bay, 22.0);
    radial_ticks(&mut s, "partitions", bay, 22.0, 26.0, 15.0, 12);

    // ---------------------------------------------------------- openings ---
    // Tower doors (four swings into the servant rooms).
    door_h(&mut s, 120.0, 130.0, 214.5, true); // NW stair
    door_v(&mut s, 224.0, 234.0, 234.5, true); // NE WC
    door_h(&mut s, 120.0, 130.0, 119.5, false); // SW coat
    door_v(&mut s, 100.0, 110.0, 234.5, true); // SE tea
    // Tower square windows (deep reveal glazing).
    window_h_at(&mut s, 120.0, 130.0, 245.5, 1.1); // NW north
    window_v_at(&mut s, 224.0, 234.0, 265.5, 1.1); // NE east
    window_v_at(&mut s, 100.0, 110.0, 108.5, 1.1); // SW west
    window_h_at(&mut s, 244.0, 254.0, 88.5, 1.1); // SE south

    // ------------------------------------------------------------- water ---
    // Reflecting pool east of the east opening, with an inner border and
    // ripple strokes kept clear of the rotated label.
    s.rect("water", 274.0, 138.0, 296.0, 196.0);
    s.rect("water", 277.0, 141.0, 293.0, 193.0);
    for y in [145.5, 150.5, 178.0, 183.0, 188.5] {
        s.line("water", (280.0, y), (290.0, y));
    }

    // --------------------------------------------------------- furniture ---
    // Window benches along all four inner faces, flanking the openings.
    for (x1, x2) in [(150.0, 176.0), (198.0, 224.0)] {
        s.rect("furniture", x1, 226.0, x2, 232.0); // north
        s.rect("furniture", x1, 102.0, x2, 108.0); // south
    }
    for (y1, y2) in [(130.0, 152.0), (182.0, 204.0)] {
        s.rect("furniture", 122.5, y1, 128.5, y2); // west
        s.rect("furniture", 245.5, y1, 251.5, y2); // east
    }
    // NW stair treads.
    for i in 0..8 {
        let y = 227.0 + i as f64 * 1.9;
        s.line("furniture", (111.5, y), (136.5, y));
    }
    // NE shaft duct and WC fixture.
    s.circle("furniture", (254.0, 236.0), 4.5);
    s.circle("furniture", (254.0, 236.0), 2.0);
    s.rect("furniture", 248.0, 219.5, 258.0, 224.0);
    // SW coat bench.
    s.rect("furniture", 112.0, 92.5, 136.0, 97.0);
    // SE tea counter and sink.
    s.rect("furniture", 246.0, 106.0, 262.0, 113.0);
    s.circle("furniture", (254.0, 109.5), 2.2);

    // -------------------------------------------------------------- grid ---
    // Plinth outline and approach paths.
    s.rect("grid", 100.0, 80.0, 274.0, 254.0);
    s.line("grid", (72.0, 161.0), (112.0, 161.0));
    s.line("grid", (72.0, 173.0), (112.0, 173.0));
    s.line("grid", (181.0, 64.0), (181.0, 92.0));
    s.line("grid", (193.0, 64.0), (193.0, 92.0));
    s.line("grid", (262.0, 161.0), (274.0, 161.0));
    s.line("grid", (262.0, 173.0), (274.0, 173.0));
    // Setting-out bubbles.
    for (x, label) in [(117.0, "A"), (187.0, "B"), (257.0, "C")] {
        s.line("grid", (x, 259.0), (x, 263.2));
        bubble(&mut s, (x, 267.0), 3.8, label, 2.7);
    }
    for (y, label) in [(97.0, "1"), (167.0, "2"), (237.0, "3")] {
        s.line("grid", (300.0, y), (312.4, y));
        bubble(&mut s, (316.2, y), 3.8, label, 2.7);
    }

    // ------------------------------------------------------------- notes ---
    s.text_c("notes", (187.0, 134.5), 3.2, "CENTRAL ROOM BAY");
    s.text_c("notes", (187.0, 128.2), 2.3, "SERVED SPACE");
    s.text("notes", (100.0, 257.2), 2.1, "PLINTH EDGE");
    s.text_c("notes", (124.0, 251.6), 2.3, "SERVANT · STAIR");
    s.text_c("notes", (250.0, 251.6), 2.3, "SERVANT · WC");
    s.text_c("notes", (124.0, 83.3), 2.3, "SERVANT · COAT");
    s.text_c("notes", (250.0, 83.3), 2.3, "SERVANT · TEA");
    s.text_c("notes", (124.0, 106.0), 2.3, "COAT");
    s.text_c("notes", (248.5, 100.6), 2.3, "TEA");
    s.text_c("notes", (242.0, 237.0), 2.3, "WC");
    s.text("notes", (70.0, 178.0), 2.4, "ENTRY AXIS · WEST");
    s.text("notes", (196.0, 67.2), 2.2, "SOUTH AXIS");
    s.text_rot("notes", (287.0, 153.5), 2.2, 90.0, "REFLECTING POOL");
    arrow(&mut s, "notes", (74.0, 167.0), (108.0, 167.0), 2.6);
    arrow(&mut s, "notes", (187.0, 65.0), (187.0, 88.0), 2.6);
    // North arrow, top-left.
    arrow(&mut s, "notes", (30.0, 240.0), (30.0, 256.0), 2.6);
    s.text_c("notes", (30.0, 261.0), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "03",
        slug: "kahn-served-servant-square",
        architect: "Louis Kahn",
        short: "Louis Kahn",
        theme: "SERVED / SERVANT SQUARE · THICK WALLS · DEEP CIRCULAR OPENINGS · CORNER TOWERS",
        notes: &notes,
    };
    s.finish(&meta, derived.unwrap_or(0))
}
