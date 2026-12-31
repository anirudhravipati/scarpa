//! Study 06 — nominal study in the manner of Jørn Utzon.
//!
//! Original authored geometry: an additive courtyard house on a 36 mm module
//! (3.6 m implied at 1:100), grid origin (52, 92). Every addition shares one
//! full module side with the existing fabric:
//!   Phase 1 — a seven-module spine (row 2): rooms alternating with courts.
//!   Phase 2 — four upper rooms above the spine rooms; the three courts are
//!             two modules deep and walled, each with a south gate.
//!   Phase 3 — three add-ons: STUDY, BATH / GUEST, STORE.
//! Free module corners are marked with plus ticks. Original — not Kingo,
//! not any real Utzon project.

use crate::draft::*;
use crate::sheet::Sheet;

const NOTES: [&str; 6] = [
    "Module = 36 mm square, 3.6 m implied.",
    "Every added module shares one full side.",
    "Rooms alternate with two-module courts.",
    "Courts are walled with a south gate.",
    "Phases: spine, upper rooms, 3 add-ons.",
    "All layers share one default style.",
];

const X0: f64 = 52.0;
const Y0: f64 = 92.0;
const M: f64 = 36.0;
const WT: f64 = 2.4;

fn gx(c: i32) -> f64 {
    X0 + c as f64 * M
}
fn gy(r: i32) -> f64 {
    Y0 + r as f64 * M
}

enum Open {
    Window,
    DoorUp,
    DoorDown,
}

fn h_edge(s: &mut Sheet, x1: f64, x2: f64, yc: f64, opening: Option<(f64, f64, Open)>) {
    match opening {
        None => {
            s.hwall(x1, x2, yc, WT);
        }
        Some((a, b, kind)) => {
            if a > x1 + 0.01 {
                s.hwall(x1, a, yc, WT);
            }
            if b < x2 - 0.01 {
                s.hwall(b, x2, yc, WT);
            }
            match kind {
                Open::Window => window_h(s, a, b, yc),
                Open::DoorUp => door_h(s, a, b, yc, true),
                Open::DoorDown => door_h(s, a, b, yc, false),
            }
        }
    }
}

enum VOpen {
    Window,
    DoorEast,
}

fn v_edge(s: &mut Sheet, xc: f64, y1: f64, y2: f64, opening: Option<(f64, f64, VOpen)>) {
    match opening {
        None => {
            s.vwall(xc, y1, y2, WT);
        }
        Some((a, b, kind)) => {
            if a > y1 + 0.01 {
                s.vwall(xc, y1, a, WT);
            }
            if b < y2 - 0.01 {
                s.vwall(xc, b, y2, WT);
            }
            match kind {
                VOpen::Window => window_v(s, a, b, xc),
                VOpen::DoorEast => door_v(s, a, b, xc, true),
            }
        }
    }
}

/// Which module cells are built (rooms and courts).
fn built(c: i32, r: i32) -> bool {
    matches!(
        (c, r),
        // rooms: ENTRY, LIVING, DINING, KITCHEN / BED 1, BED 2, PANTRY, STUDIO
        (0, 1) | (2, 1) | (4, 1) | (6, 1) | (0, 2) | (2, 2) | (4, 2) | (6, 2)
            // add-ons: STUDY, BATH / GUEST, STORE
            | (2, 3) | (4, 3) | (4, 0)
            // courts: two modules deep each
            | (1, 1) | (1, 2) | (3, 1) | (3, 2) | (5, 1) | (5, 2)
    )
}

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("utzon-additive-courtyard");

    // ------------------------------------------------------------- walls ---
    // Horizontal edges, y = 128 (south line of row 1 / court gates).
    h_edge(&mut s, gx(0), gx(1), gy(1), Some((60.0, 80.0, Open::Window))); // A south
    h_edge(&mut s, gx(2), gx(3), gy(1), Some((134.0, 150.0, Open::Window))); // B south
    h_edge(
        &mut s,
        gx(4),
        gx(5),
        gy(1),
        Some((208.0, 218.0, Open::DoorDown)),
    ); // C / K shared
    h_edge(&mut s, gx(6), gx(7), gy(1), Some((280.0, 296.0, Open::Window))); // D south
    // y = 164 (between row 1 and row 2).
    h_edge(&mut s, gx(0), gx(1), gy(2), Some((66.0, 76.0, Open::DoorUp))); // A / E
    h_edge(&mut s, gx(2), gx(3), gy(2), Some((138.0, 148.0, Open::DoorUp))); // B / F
    h_edge(&mut s, gx(4), gx(5), gy(2), Some((210.0, 220.0, Open::DoorUp))); // C / G
    h_edge(&mut s, gx(6), gx(7), gy(2), Some((280.0, 290.0, Open::DoorUp))); // D / H
    // y = 200 (north edge of row 2).
    h_edge(&mut s, gx(0), gx(1), gy(3), Some((62.0, 78.0, Open::Window))); // E north
    h_edge(&mut s, gx(2), gx(3), gy(3), Some((138.0, 148.0, Open::DoorUp))); // F / I
    h_edge(&mut s, gx(4), gx(5), gy(3), Some((210.0, 220.0, Open::DoorUp))); // G / J
    h_edge(&mut s, gx(6), gx(7), gy(3), Some((280.0, 296.0, Open::Window))); // H north
    // y = 236 (north edge of row 3 add-ons) and y = 92 (south edge of STORE).
    h_edge(&mut s, gx(2), gx(3), gy(4), Some((134.0, 150.0, Open::Window))); // I north
    h_edge(&mut s, gx(4), gx(5), gy(4), Some((206.0, 222.0, Open::Window))); // J north
    h_edge(&mut s, gx(4), gx(5), gy(0), Some((206.0, 222.0, Open::Window))); // K south

    // Vertical edges, row 1 (y 128..164).
    v_edge(
        &mut s,
        gx(0),
        gy(1),
        gy(2),
        Some((140.0, 150.0, VOpen::DoorEast)),
    ); // entry
    v_edge(
        &mut s,
        gx(1),
        gy(1),
        gy(2),
        Some((136.0, 146.0, VOpen::DoorEast)),
    ); // A -> court 1
    v_edge(
        &mut s,
        gx(2),
        gy(1),
        gy(2),
        Some((142.0, 152.0, VOpen::DoorEast)),
    ); // court 1 -> B
    v_edge(
        &mut s,
        gx(3),
        gy(1),
        gy(2),
        Some((140.0, 150.0, VOpen::DoorEast)),
    ); // B -> court 2
    v_edge(
        &mut s,
        gx(4),
        gy(1),
        gy(2),
        Some((142.0, 152.0, VOpen::DoorEast)),
    ); // court 2 -> C
    v_edge(
        &mut s,
        gx(5),
        gy(1),
        gy(2),
        Some((140.0, 150.0, VOpen::DoorEast)),
    ); // C -> court 3
    v_edge(
        &mut s,
        gx(6),
        gy(1),
        gy(2),
        Some((142.0, 152.0, VOpen::DoorEast)),
    ); // court 3 -> D
    v_edge(
        &mut s,
        gx(7),
        gy(1),
        gy(2),
        Some((138.0, 154.0, VOpen::Window)),
    ); // D east
    // Row 2 (y 164..200).
    v_edge(
        &mut s,
        gx(0),
        gy(2),
        gy(3),
        Some((174.0, 190.0, VOpen::Window)),
    ); // E west
    v_edge(
        &mut s,
        gx(1),
        gy(2),
        gy(3),
        Some((174.0, 184.0, VOpen::DoorEast)),
    ); // E -> court 1
    v_edge(
        &mut s,
        gx(2),
        gy(2),
        gy(3),
        Some((174.0, 184.0, VOpen::DoorEast)),
    ); // court 1 -> F
    v_edge(
        &mut s,
        gx(3),
        gy(2),
        gy(3),
        Some((174.0, 190.0, VOpen::Window)),
    ); // F -> court 2
    v_edge(
        &mut s,
        gx(4),
        gy(2),
        gy(3),
        Some((174.0, 184.0, VOpen::DoorEast)),
    ); // court 2 -> G
    v_edge(
        &mut s,
        gx(5),
        gy(2),
        gy(3),
        Some((174.0, 190.0, VOpen::Window)),
    ); // G -> court 3
    v_edge(
        &mut s,
        gx(6),
        gy(2),
        gy(3),
        Some((174.0, 184.0, VOpen::DoorEast)),
    ); // court 3 -> H
    v_edge(
        &mut s,
        gx(7),
        gy(2),
        gy(3),
        Some((174.0, 190.0, VOpen::Window)),
    ); // H east
    // Row 3 add-ons (y 200..236) and STORE (y 92..128).
    v_edge(
        &mut s,
        gx(2),
        gy(3),
        gy(4),
        Some((210.0, 226.0, VOpen::Window)),
    ); // I west
    v_edge(
        &mut s,
        gx(3),
        gy(3),
        gy(4),
        Some((210.0, 226.0, VOpen::Window)),
    ); // I east
    v_edge(
        &mut s,
        gx(4),
        gy(3),
        gy(4),
        Some((212.0, 224.0, VOpen::Window)),
    ); // J west
    v_edge(
        &mut s,
        gx(5),
        gy(3),
        gy(4),
        Some((212.0, 224.0, VOpen::Window)),
    ); // J east
    v_edge(
        &mut s,
        gx(4),
        gy(0),
        gy(1),
        Some((102.0, 118.0, VOpen::Window)),
    ); // K west
    v_edge(
        &mut s,
        gx(5),
        gy(0),
        gy(1),
        Some((102.0, 118.0, VOpen::Window)),
    ); // K east

    // Court garden walls: full north wall, south wall split by a 12 mm gate.
    for c in [1, 3, 5] {
        s.hwall(gx(c), gx(c + 1), gy(3), 2.0);
        s.hwall(gx(c), gx(c) + 12.0, gy(1), 2.0);
        s.hwall(gx(c) + 24.0, gx(c + 1), gy(1), 2.0);
    }

    // -------------------------------------------------------- partitions ---
    // Light fit-out screens within modules (1.6-2.0 mm):
    // BEDROOM 1: built-in wardrobe screen making an L-shaped niche.
    s.band("partitions", (53.2, 192.0), (62.0, 192.0), 1.6);
    // KITCHEN: screen closing the end of the counter run.
    s.band("partitions", (296.0, 162.0), (302.8, 162.0), 1.6);
    // STORE: shelving back wall.
    s.band("partitions", (217.0, 96.0), (217.0, 110.0), 2.0);

    // ---------------------------------------------------------- openings ---
    // Court gates (swing north into each court).
    for c in [1, 3, 5] {
        door_h(&mut s, gx(c) + 12.0, gx(c) + 24.0, gy(1), true);
    }

    // ------------------------------------------------------------- water ---
    // Pool in court 2.
    s.rect("water", 168.0, 150.0, 188.0, 162.0);
    s.rect("water", 170.0, 151.5, 186.0, 160.5);
    s.line("water", (174.0, 154.0), (182.0, 154.0));
    s.line("water", (174.0, 157.2), (182.0, 157.2));

    // --------------------------------------------------------- furniture ---
    // Court 1: tree and bench. Court 2: bench. Court 3: tree and bench.
    ringed_circle(&mut s, "furniture", (106.0, 164.0), 7.0, 1.2);
    s.rect("furniture", 89.5, 172.0, 93.5, 186.0);
    s.rect("furniture", 161.5, 168.0, 165.5, 184.0);
    ringed_circle(&mut s, "furniture", (250.0, 164.0), 7.0, 1.2);
    s.rect("furniture", 262.5, 166.0, 266.5, 182.0);
    // ENTRY: bench.
    s.rect("furniture", 68.0, 132.0, 84.0, 135.5);
    // LIVING: sofa and low table.
    s.rect("furniture", 138.0, 131.5, 156.0, 136.0);
    s.rect("furniture", 138.0, 139.0, 152.0, 144.0);
    // DINING: table and three chairs.
    s.rect("furniture", 208.0, 132.5, 226.0, 139.5);
    for x in [211.0, 217.0, 223.0] {
        s.circle("furniture", (x, 141.5), 1.4);
    }
    // KITCHEN: counter along the east wall.
    s.rect("furniture", 296.0, 133.0, 301.8, 160.0);
    // BEDROOM 1: chair and side table.
    s.circle("furniture", (60.0, 186.0), 2.2);
    s.circle("furniture", (60.0, 179.0), 1.5);
    // BEDROOM 2: bed.
    s.rect("furniture", 146.0, 176.0, 158.0, 190.0);
    // PANTRY: counter along the east wall.
    s.rect("furniture", 224.5, 167.0, 230.4, 184.0);
    // STUDIO: desk.
    s.rect("furniture", 280.0, 178.0, 298.0, 184.0);
    // STUDY: desk and chair.
    s.rect("furniture", 128.0, 214.0, 152.0, 222.0);
    s.circle("furniture", (133.0, 211.0), 1.8);
    // BATH / GUEST: tub and WC block.
    s.rect("furniture", 199.5, 203.0, 207.5, 222.0);
    s.rect("furniture", 222.0, 204.0, 228.0, 210.0);
    // STORE: shelf.
    s.rect("furniture", 218.0, 96.0, 229.5, 110.0);

    // -------------------------------------------------------------- grid ---
    // Free module corners: plus ticks where no adjacent cell is built.
    for c in -1..=7 {
        for r in 0..=4 {
            let occupied = built(c - 1, r - 1) || built(c, r - 1) || built(c - 1, r) || built(c, r);
            if !occupied {
                let px = gx(c);
                let py = gy(r);
                s.line("grid", (px - 2.0, py), (px + 2.0, py));
                s.line("grid", (px, py - 2.0), (px, py + 2.0));
            }
        }
    }
    // Column bubbles A..G above, row bubbles 1..4 on the left.
    for c in 0..=6 {
        let cx = gx(c) + 18.0;
        let label = char::from(b'A' + c as u8).to_string();
        s.line("grid", (cx, 242.0), (cx, 244.4));
        bubble(&mut s, (cx, 248.2), 3.8, &label, 2.7);
    }
    for r in 0..=3 {
        let y = gy(r + 1);
        let cx = gx(0) - 14.0;
        s.line("grid", (cx + 3.8, y), (gx(0) - 4.5, y));
        bubble(&mut s, (cx, y), 3.8, &(r + 1).to_string(), 2.7);
    }

    // ------------------------------------------------------------- notes ---
    // Room labels, h 2.4, centred near the top of each module.
    let rooms: [(&str, i32, i32); 10] = [
        ("ENTRY", 0, 1),
        ("LIVING", 2, 1),
        ("DINING", 4, 1),
        ("KITCHEN", 6, 1),
        ("BEDROOM 1", 0, 2),
        ("BEDROOM 2", 2, 2),
        ("PANTRY", 4, 2),
        ("STUDIO", 6, 2),
        ("STUDY", 2, 3),
        ("BATH / GUEST", 4, 3),
    ];
    for (name, c, r) in rooms {
        let cx = gx(c) + 18.0;
        let cy = gy(r) + 30.4;
        s.text_c("notes", (cx, cy), 2.4, name);
    }
    s.text("notes", (200.4, 111.2), 2.4, "STORE");
    // Court labels.
    for (name, c) in [("COURT 1", 1), ("COURT 2", 3), ("COURT 3", 5)] {
        let cx = gx(c) + 18.0;
        s.text_c("notes", (cx, 193.0), 2.4, name);
    }
    // Entry arrow.
    arrow(&mut s, "notes", (22.0, 146.0), (48.0, 146.0), 2.4);
    s.text("notes", (20.0, 141.0), 2.4, "ENTRY");
    // Bottom notes: the additive rule and phases, in words.
    s.text(
        "notes",
        (52.0, 72.2),
        2.4,
        "MODULAR ADDITION — 1 MODULE = 36 x 36 mm (= 3.6 x 3.6 m implied at 1:100); every addition shares one full side.",
    );
    s.text(
        "notes",
        (52.0, 66.6),
        2.4,
        "PHASE 1: 7 SPINE MODULES (ROW 1) · PHASE 2: 4 UPPER ROOMS · PHASE 3: 3 ADD-ONS (STUDY, BATH / GUEST, STORE).",
    );
    // North arrow, top-left of the open lawn.
    arrow(&mut s, "notes", (30.0, 250.0), (30.0, 264.0), 2.6);
    s.text_c("notes", (30.0, 268.6), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "06",
        slug: "utzon-additive-courtyard",
        architect: "Jørn Utzon",
        short: "Jørn Utzon",
        theme: "ADDITIVE COURTYARD HOUSE · 36 mm MODULE · ALTERNATING ROOMS AND WALLED COURTS · PHASED GROWTH",
        notes: &notes,
    };
    s.finish(&meta, derived.unwrap_or(0))
}
