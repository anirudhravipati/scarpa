//! Study 02 — nominal study in the manner of Frank Lloyd Wright.
//!
//! Original authored geometry: a cruciform prairie plan organised around a
//! masonry hearth core at the crossing. Long east-west wings carry ribbon
//! windows and deep eaves; a north bedroom wing and a south living wing cross
//! at the hearth. A walled entry court sits west, a patterned textile-block
//! terrace with steps sits south. Nominal and original — not any real house.

use crate::draft::*;
use crate::sheet::Sheet;

const NOTES: [&str; 6] = [
    "Hearth core anchors a cruciform plan.",
    "Long east-west wings carry ribbon windows.",
    "North and south wings cross at the hearth.",
    "Terrace pattern: 4.5 mm step, true circles.",
    "Court pool and block motif are nominal.",
    "All layers share one default style.",
];

const T: f64 = 2.6; // exterior wall thickness, paper mm

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("wright-hearth-court");

    // ------------------------------------------------------------- walls ---
    // Hearth core: 34 x 40 mm masonry mass, x 163..197, y 146..186, t = 3.0.
    s.vwall(163.0, 144.5, 187.5, 3.0);
    s.vwall(197.0, 144.5, 187.5, 3.0);
    s.hwall(164.5, 195.5, 186.0, 3.0);
    s.hwall(164.5, 172.0, 146.0, 3.0);
    s.hwall(188.0, 195.5, 146.0, 3.0);
    // Firebox cheeks and back, flue, projecting hearth slab.
    s.line("walls", (170.0, 147.5), (170.0, 155.0));
    s.line("walls", (190.0, 147.5), (190.0, 155.0));
    s.line("walls", (170.0, 155.0), (190.0, 155.0));
    s.circle("walls", (180.0, 172.0), 5.0);
    s.rect("walls", 168.0, 139.0, 192.0, 144.5);

    // North wing (bedroom wing), outer x 138.7..221.3, y 184.7..259.3.
    s.vwall(140.0, 184.7, 206.0, T);
    s.vwall(140.0, 232.0, 259.3, T);
    window_v(&mut s, 206.0, 232.0, 140.0);
    s.vwall(220.0, 184.7, 200.0, T);
    s.vwall(220.0, 224.0, 230.0, T);
    s.vwall(220.0, 246.0, 259.3, T);
    window_v(&mut s, 200.0, 224.0, 220.0);
    window_v(&mut s, 230.0, 246.0, 220.0);
    s.hwall(141.3, 154.0, 258.0, T);
    s.hwall(206.0, 218.7, 258.0, T);
    window_h(&mut s, 154.0, 206.0, 258.0);
    // South boundary of the north wing, flanking the hearth core.
    s.hwall(141.3, 146.0, 186.0, T);
    s.hwall(158.0, 161.5, 186.0, T);
    s.hwall(198.5, 202.0, 186.0, T);
    s.hwall(214.0, 218.7, 186.0, T);

    // West wing (studio / entry), outer x 54.7..161.5, y 144.7..187.3.
    s.vwall(56.0, 144.7, 158.0, T);
    s.vwall(56.0, 170.0, 187.3, T);
    s.hwall(57.3, 68.0, 186.0, T);
    s.hwall(96.0, 104.0, 186.0, T);
    s.hwall(132.0, 138.7, 186.0, T);
    window_h(&mut s, 68.0, 96.0, 186.0);
    window_h(&mut s, 104.0, 132.0, 186.0);
    // West wing south wall: studio window, door to living room, living window.
    s.hwall(57.3, 68.0, 146.0, T);
    window_h(&mut s, 68.0, 104.0, 146.0);
    s.hwall(104.0, 120.0, 146.0, T);
    s.hwall(132.0, 138.0, 146.0, T);
    window_h(&mut s, 138.0, 161.5, 146.0);

    // East wing (dining / kitchen), outer x 198.5..305.3, y 144.7..187.3.
    s.vwall(304.0, 144.7, 156.0, T);
    s.vwall(304.0, 176.0, 187.3, T);
    window_v(&mut s, 156.0, 176.0, 304.0);
    s.hwall(198.5, 228.0, 186.0, T);
    s.hwall(286.0, 302.7, 186.0, T);
    window_h(&mut s, 228.0, 286.0, 186.0);
    s.hwall(198.5, 204.0, 146.0, T);
    s.hwall(216.0, 224.0, 146.0, T);
    s.hwall(276.0, 302.7, 146.0, T);
    window_h(&mut s, 224.0, 276.0, 146.0);

    // South wing (living room), outer x 114.7..245.3, y 98.7..144.7.
    s.vwall(116.0, 98.7, 110.0, T);
    s.vwall(116.0, 136.0, 144.7, T);
    window_v(&mut s, 110.0, 136.0, 116.0);
    s.vwall(244.0, 98.7, 110.0, T);
    s.vwall(244.0, 136.0, 144.7, T);
    window_v(&mut s, 110.0, 136.0, 244.0);
    s.hwall(117.3, 144.0, 100.0, T);
    s.hwall(216.0, 242.7, 100.0, T);
    window_h(&mut s, 144.0, 164.0, 100.0);
    window_h(&mut s, 196.0, 216.0, 100.0);

    // Walled entry court west of the west wing (low walls, 2.2 thick).
    s.hwall(22.0, 56.0, 196.0, 2.2);
    s.hwall(22.0, 56.0, 140.0, 2.2);
    s.vwall(22.0, 138.9, 159.0, 2.2);
    s.vwall(22.0, 171.0, 197.1, 2.2);

    // Garden terrace kerbs south of the living room.
    s.hwall(128.0, 232.0, 66.0, 2.2);
    s.vwall(128.0, 64.9, 88.0, 2.2);
    s.vwall(232.0, 64.9, 88.0, 2.2);
    // Three steps between the terrace and the living-room doors.
    for y in [90.0, 92.5, 95.0] {
        s.line("walls", (158.0, y), (202.0, y));
    }

    // -------------------------------------------------------- partitions ---
    // Bedroom spine partition, x = 180.
    s.band("partitions", (180.0, 187.3), (180.0, 256.7), 1.4);
    // Bath partitions with doors at y = 222.
    s.band("partitions", (141.3, 222.0), (152.0, 222.0), 1.4);
    s.band("partitions", (162.0, 222.0), (179.3, 222.0), 1.4);
    s.band("partitions", (180.7, 222.0), (196.0, 222.0), 1.4);
    s.band("partitions", (206.0, 222.0), (218.7, 222.0), 1.4);

    // ---------------------------------------------------------- openings ---
    // Exterior / entry doors.
    door_v(&mut s, 158.0, 170.0, 56.0, true); // court -> studio
    door_h(&mut s, 120.0, 132.0, 146.0, false); // studio -> living
    door_h(&mut s, 204.0, 216.0, 146.0, true); // living -> dining
    door_h(&mut s, 146.0, 158.0, 186.0, true); // living side -> bedroom 1
    door_h(&mut s, 202.0, 214.0, 186.0, true); // dining side -> bedroom 2
    double_door_h(&mut s, 164.0, 196.0, 100.0, true); // terrace -> living (inward)
    // Bath doors.
    door_h(&mut s, 152.0, 162.0, 222.0, true);
    door_h(&mut s, 196.0, 206.0, 222.0, true);

    // ------------------------------------------------------------- water ---
    // Shallow rectangular pool in the entry court, with two ripple strokes.
    s.rect("water", 27.0, 178.0, 51.0, 192.0);
    s.rect("water", 29.0, 180.0, 49.0, 190.0);
    s.line("water", (39.0, 183.4), (47.0, 183.4));
    s.line("water", (40.0, 186.8), (48.0, 186.8));

    // --------------------------------------------------------- furniture ---
    // Studio desk and three chairs.
    s.rect("furniture", 72.0, 150.0, 108.0, 156.0);
    for x in [78.0, 90.0, 102.0] {
        s.circle("furniture", (x, 159.6), 1.9);
    }
    // Inglenook benches flanking the hearth slab.
    s.rect("furniture", 130.0, 139.5, 158.0, 144.5);
    s.rect("furniture", 202.0, 139.5, 230.0, 144.5);
    // Living-room low table and two armchairs.
    s.rect("furniture", 168.0, 118.0, 194.0, 126.0);
    s.rect("furniture", 154.0, 115.0, 163.0, 125.5);
    s.rect("furniture", 201.0, 115.0, 210.0, 125.5);
    // Dining table, eight chairs, sideboard.
    s.rect("furniture", 230.0, 156.0, 280.0, 168.0);
    for x in [238.0, 250.0, 262.0, 274.0] {
        s.circle("furniture", (x, 152.8), 2.1);
        s.circle("furniture", (x, 171.2), 2.1);
    }
    s.rect("furniture", 289.0, 150.0, 301.0, 172.0);
    // Beds in bedroom 1 and bedroom 2, tubs in the two baths.
    s.rect("furniture", 163.0, 190.0, 177.0, 208.0);
    s.rect("furniture", 184.0, 190.0, 198.0, 208.0);
    s.rect("furniture", 143.0, 246.0, 158.0, 255.0);
    s.rect("furniture", 184.0, 246.0, 199.0, 255.0);

    // -------------------------------------------------------------- grid ---
    // Entry-court paving lattice (8 mm joints).
    // The lattice stops at the pool kerb (pool occupies x 27..51, y 178..192).
    for x in [29.0, 36.0, 43.0, 50.0] {
        s.line("grid", (x, 141.1), (x, 178.0));
        s.line("grid", (x, 192.0), (x, 194.9));
    }
    for y in [148.0, 156.0, 164.0, 172.0] {
        s.line("grid", (23.1, y), (54.7, y));
    }
    // Textile-block motif on the terrace: 4.5 mm module of true circles,
    // four rows of 22, clear of the door swings.
    for row in 0..4 {
        let y = 69.0 + row as f64 * 4.5;
        for col in 0..22 {
            let x = 132.0 + col as f64 * 4.5;
            s.circle("grid", (x, y), 1.1);
        }
    }
    // Setting-out bubbles with short stubs, no axes through the drawing.
    for (x, label) in [
        (56.0, "A"),
        (116.0, "B"),
        (180.0, "C"),
        (244.0, "D"),
        (304.0, "E"),
    ] {
        s.line("grid", (x, 260.3), (x, 262.4));
        bubble(&mut s, (x, 266.2), 3.8, label, 2.7);
    }
    for (y, label) in [(100.0, "1"), (146.0, "2"), (186.0, "3"), (258.0, "4")] {
        s.line("grid", (306.0, y), (312.4, y));
        bubble(&mut s, (316.2, y), 3.8, label, 2.7);
    }

    // ------------------------------------------------------------- notes ---
    s.text("notes", (31.0, 184.0), 2.4, "POOL");
    s.text_c("notes", (180.0, 181.0), 2.4, "HEARTH");
    s.text_c("notes", (160.3, 214.5), 2.5, "BEDROOM 1");
    s.text_c("notes", (160.3, 238.0), 2.3, "BATH 1");
    s.text_c("notes", (203.5, 214.5), 2.5, "BEDROOM 2");
    s.text_c("notes", (203.5, 238.0), 2.3, "BATH 2");
    s.text_c("notes", (100.0, 178.5), 2.9, "STUDIO / ENTRY");
    s.text_c("notes", (250.0, 179.5), 2.9, "DINING / KITCHEN");
    s.text_c("notes", (144.0, 133.0), 2.9, "LIVING ROOM");
    s.text("notes", (26.0, 201.5), 2.4, "ENTRY COURT");
    s.text("notes", (14.8, 168.6), 2.2, "ENTRY");
    arrow(&mut s, "notes", (15.0, 164.5), (21.0, 164.5), 2.0);
    s.text("notes", (134.0, 86.3), 2.2, "TEXTILE-BLOCK TERRACE");
    s.text("notes", (206.0, 91.6), 2.1, "STEPS");
    // North arrow, top-left.
    arrow(&mut s, "notes", (28.0, 240.0), (28.0, 255.0), 2.6);
    s.text_c("notes", (28.0, 259.4), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "02",
        slug: "wright-hearth-court",
        architect: "Frank Lloyd Wright",
        short: "Frank Lloyd Wright",
        theme: "CRUCIFORM PRAIRIE PLAN · HEARTH CORE · RIBBON WINDOWS · TEXTILE-BLOCK TERRACE",
        notes: &notes,
    };
    let _ = derived;
    s.finish(&meta, derived.unwrap_or(0))
}
