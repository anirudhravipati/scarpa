//! Study 01 — nominal study in the manner of Carlo Scarpa.
//!
//! Original authored geometry: a small pavilion north of a long reflecting
//! channel, entered off-axis on stepping stones. Layered edges: an outer
//! freestanding stone screen in front of the north wall with a gateway, a
//! planted reveal strip behind an inner screen wall, a semicircular apse on
//! the east wall and a circular basin in the water. None of it is traced from
//! or dimensioned after any real building.

use crate::draft::*;
use crate::sheet::{polar, Sheet};

const NOTES: [&str; 6] = [
    "Joint details: wall, reveal, screen.",
    "Off-axis entry crosses water on stones.",
    "True arcs: apse, basin, door swings.",
    "Stone reveals read as layered edges.",
    "Rooms and furniture are nominal only.",
    "All layers share one default style.",
];

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("scarpa-jointed-threshold");

    // ------------------------------------------------------------- walls ---
    // Water-channel stone kerbs with a threshold gap on the entry axis (x=110).
    s.hwall(38.0, 106.5, 75.2, 2.6);
    s.hwall(113.5, 326.0, 75.2, 2.6);
    s.hwall(38.0, 106.5, 98.8, 2.6);
    s.hwall(113.5, 326.0, 98.8, 2.6);
    s.vwall(39.3, 73.9, 100.1, 2.6);
    s.vwall(324.7, 73.9, 100.1, 2.6);

    // Stepping stones across the channel and on the banks (stone circles).
    for (x, y) in [
        (110.0, 70.8),
        (110.0, 79.6),
        (110.0, 84.6),
        (110.0, 89.6),
        (110.0, 94.6),
        (110.0, 103.4),
    ] {
        s.circle("walls", (x, y), 2.2);
    }

    // Pavilion envelope: centred walls x=70..290, y=108..232, thickness 2.6.
    // South wall (openings: entry 104..116, windows 150..192 and 226..258).
    for (a, b) in [(68.7, 104.0), (116.0, 150.0), (192.0, 226.0), (258.0, 291.3)] {
        s.hwall(a, b, 108.0, 2.6);
    }
    // North wall (windows 120..156 and 196..232; the gap at 196..232 lines up
    // with the gateway in the outer stone screen).
    for (a, b) in [(68.7, 120.0), (156.0, 196.0), (232.0, 291.3)] {
        s.hwall(a, b, 232.0, 2.6);
    }
    // West wall with a slit window at y=150..164.
    for (a, b) in [(109.3, 150.0), (164.0, 230.7)] {
        s.vwall(70.0, a, b, 2.6);
    }
    // East wall interrupted by the semicircular apse (centre 290,170).
    for (a, b) in [(109.3, 145.5), (194.5, 230.7)] {
        s.vwall(290.0, a, b, 2.6);
    }
    s.arc_band("walls", (290.0, 170.0), 21.0, 24.5, 270.0, 180.0);

    // Outer freestanding stone screen north of the pavilion, with a gateway
    // aligned to the north window at x=196..232.
    s.band("walls", (96.0, 239.0), (196.0, 239.0), 2.6);
    s.band("walls", (232.0, 239.0), (302.0, 239.0), 2.6);

    // -------------------------------------------------------- partitions ---
    // Entry vestibule in the south-west corner: partition at x=124 with a door
    // at y=136..148, and a return wall at y=168.
    s.band("partitions", (124.0, 109.3), (124.0, 136.0), 1.6);
    s.band("partitions", (124.0, 148.0), (124.0, 168.0), 1.6);
    s.band("partitions", (71.3, 168.0), (124.8, 168.0), 1.6);
    // Freestanding screen separating the entry zone from the apse bay.
    s.band("partitions", (162.0, 172.0), (162.0, 206.0), 1.8);
    // Reveal screen parallel to the north wall, leaving a 15.6 mm strip.
    s.band("partitions", (138.0, 214.2), (258.0, 214.2), 1.8);

    // ---------------------------------------------------------- openings ---
    door_h(&mut s, 104.0, 116.0, 108.0, true);
    window_h(&mut s, 150.0, 192.0, 108.0);
    window_h(&mut s, 226.0, 258.0, 108.0);
    window_h(&mut s, 120.0, 156.0, 232.0);
    window_h(&mut s, 196.0, 232.0, 232.0);
    window_v(&mut s, 150.0, 164.0, 70.0);
    door_v(&mut s, 136.0, 148.0, 124.0, true);

    // ------------------------------------------------------------- water ---
    s.poly(
        "water",
        &[(44.0, 76.5), (322.0, 76.5), (322.0, 97.5), (44.0, 97.5)],
        true,
    );
    // Ripple strokes, kept clear of the labels and the circular basin.
    let rows = [80.2, 83.5, 86.8, 90.1, 93.2, 95.4];
    for (ri, &y) in rows.iter().enumerate() {
        let offset = if ri % 2 == 0 { 0.0 } else { 7.0 };
        let mut x = 48.0 + offset;
        while x + 7.0 <= 318.0 {
            let (a, b) = (x, x + 7.0);
            let blocked_label = b > 52.0 && a < 112.0 && y > 78.0 && y < 94.0;
            let blocked_basin = b > 238.0 && a < 290.0;
            if !blocked_label && !blocked_basin {
                s.line("water", (a, y), (b, y));
            }
            x += 14.0;
        }
    }
    // Circular basin with an inner ring and twelve radial ticks.
    let basin = (256.0, 87.0);
    s.circle("water", basin, 8.0);
    s.circle("water", basin, 6.0);
    radial_ticks(&mut s, "water", basin, 6.2, 7.8, 15.0, 12);

    // --------------------------------------------------------- furniture ---
    // Main-room table and six chairs.
    s.rect("furniture", 190.0, 122.0, 226.0, 134.0);
    for x in [196.0, 208.0, 220.0] {
        s.circle("furniture", (x, 119.2), 2.0);
        s.circle("furniture", (x, 136.8), 2.0);
    }
    // Round table and three stools in the apse.
    let apse_table = (301.0, 170.0);
    s.circle("furniture", apse_table, 5.0);
    for ang in [30.0, 150.0, 270.0] {
        s.circle("furniture", polar(apse_table, 8.2, ang), 1.6);
    }
    // Long stone bench on the room side of the reveal screen.
    s.rect("furniture", 170.0, 208.5, 236.0, 212.0);
    // Vestibule console and stool.
    s.rect("furniture", 73.5, 112.0, 78.5, 140.0);
    s.circle("furniture", (92.0, 126.0), 2.4);

    // -------------------------------------------------------------- grid ---
    // Setting-out bubbles (short stubs, no axes through the drawing).
    for (x, label) in [(70.0, "A"), (180.0, "B"), (290.0, "C")] {
        s.line("grid", (x, 247.0), (x, 253.6));
        bubble(&mut s, (x, 258.0), 4.0, label, 2.8);
    }
    for (y, label) in [(108.0, "1"), (170.0, "2"), (232.0, "3")] {
        s.line("grid", (53.0, y), (58.0, y));
        bubble(&mut s, (48.0, y), 4.0, label, 2.8);
    }

    // ------------------------------------------------------------- notes ---
    s.text("notes", (56.0, 88.6), 2.8, "WATER COURT");
    s.text("notes", (56.0, 81.4), 2.05, "REFLECTING CHANNEL");
    s.text("notes", (268.0, 90.6), 2.2, "CIRCULAR BASIN");
    s.text("notes", (126.0, 102.0), 2.1, "PAVING / TERRACE");
    s.text("notes", (79.0, 154.0), 2.5, "VESTIBULE");
    s.text_c("notes", (182.0, 190.0), 3.4, "MAIN ROOM");
    s.text_c("notes", (182.0, 185.0), 2.1, "NOMINAL GALLERY / ROOM");
    s.text("notes", (232.0, 145.0), 2.3, "SEMICIRCULAR NICHE");
    s.text("notes", (142.0, 222.2), 2.2, "STONE REVEAL");
    s.text("notes", (170.0, 205.3), 2.1, "STONE BENCH");
    s.text("notes", (104.0, 245.0), 2.4, "OUTER STONE SCREEN — LAYERED EDGE");
    s.text("notes", (204.0, 245.0), 2.2, "GATEWAY");
    s.text("notes", (116.5, 65.0), 2.4, "ENTRY — OFF-AXIS");
    arrow(&mut s, "notes", (110.0, 62.6), (110.0, 68.2), 2.4);

    // North arrow, top-left of the plan field.
    arrow(&mut s, "notes", (28.0, 244.0), (28.0, 259.0), 2.6);
    s.text_c("notes", (28.0, 263.0), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "01",
        slug: "scarpa-jointed-threshold",
        architect: "Carlo Scarpa",
        short: "Carlo Scarpa",
        theme: "JOINTED THRESHOLDS · STONE REVEALS · WATER COURT · OFF-AXIS ENTRY",
        notes: &notes,
    };
    s.finish(&meta, derived.unwrap_or(0))
}
