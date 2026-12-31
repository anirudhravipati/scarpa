//! Study 05 — nominal study in the manner of Alvar Aalto.
//!
//! Original authored geometry: a fan plan radiating from a circular entrance
//! hub at O = (108, 132). A 54-degree fan hall (auditorium) opens north-east
//! with two blocks of curved seating and a radial label aisle. A 20-degree
//! wedge on the south-east holds an open courtyard with a curved reflecting
//! pool, wrapped by a curved reading wing (-24..-4 degrees) whose aisle
//! carries three circular roof light wells (LW). Original — not any real
//! library or hall.

use crate::draft::*;
use crate::sheet::{polar, Sheet};

const NOTES: [&str; 6] = [
    "Fan hall radiates from the entrance hub.",
    "Seating arcs flank a central label aisle.",
    "Curved reading wing wraps a wedge court.",
    "Courtyard holds a curved reflecting pool.",
    "LW rings mark three roof light wells.",
    "All layers share one default style.",
];

const O: (f64, f64) = (108.0, 132.0);

pub fn build(derived: Option<u64>) -> Sheet {
    let mut s = Sheet::new("aalto-fan-courtyard");

    // ------------------------------------------------------------- walls ---
    // Entrance hub: ring wall r 14..18 with two openings: a glazed bay to the
    // courtyard (-24..-6) and the entrance from the south (250..290), plus
    // the wide opening to the fan hall (4..52).
    s.arc_band("walls", O, 14.0, 18.0, -70.0, 46.0); // -70 .. -24
    s.arc_band("walls", O, 14.0, 18.0, -6.0, 10.0); // -6 .. 4
    s.arc_band("walls", O, 14.0, 18.0, 52.0, 198.0); // 52 .. 250

    // Fan hall: radial walls at 0 and 54 degrees, outer curved wall band.
    s.band("walls", polar(O, 18.0, 0.0), polar(O, 124.0, 0.0), 4.0);
    s.band("walls", polar(O, 18.0, 54.0), polar(O, 124.0, 54.0), 4.0);
    s.arc_band("walls", O, 124.0, 128.0, 0.0, 54.0);

    // Reading wing: outer arc band r 146..150 over -24..-4 degrees, radial
    // end walls, inner arc wall r 102..106 split by a glazed bay (-17..-11).
    s.arc_band("walls", O, 146.0, 150.0, -24.0, 20.0);
    s.band("walls", polar(O, 102.0, -24.0), polar(O, 146.0, -24.0), 4.0);
    s.band("walls", polar(O, 102.0, -4.0), polar(O, 146.0, -4.0), 4.0);
    s.arc_band("walls", O, 102.0, 106.0, -24.0, 7.0); // -24 .. -17
    s.arc_band("walls", O, 102.0, 106.0, -11.0, 7.0); // -11 .. -4

    // -------------------------------------------------------- partitions ---
    // Stage front arc r 32 over 2..50 degrees and its two side returns.
    s.arc("partitions", O, 32.0, 2.0, 48.0);
    s.line("partitions", polar(O, 18.0, 2.0), polar(O, 32.0, 2.0));
    s.line("partitions", polar(O, 18.0, 50.0), polar(O, 32.0, 50.0));

    // ---------------------------------------------------------- openings ---
    // Hub glazed bay to the courtyard (double arc glazing with three ticks).
    s.arc("openings", O, 15.2, -24.0, 18.0);
    s.arc("openings", O, 16.8, -24.0, 18.0);
    for ang in [-24.0, -15.0, -6.0] {
        s.line("openings", polar(O, 15.2, ang), polar(O, 16.8, ang));
    }
    // Reading-wing glass bay facing the courtyard (-17..-11).
    s.arc("openings", O, 103.2, -17.0, 6.0);
    s.arc("openings", O, 104.8, -17.0, 6.0);
    for ang in [-17.0, -14.0, -11.0] {
        s.line("openings", polar(O, 103.2, ang), polar(O, 104.8, ang));
    }
    // Curved window band embedded in the fan hall's outer wall (8..46).
    s.arc("openings", O, 125.2, 8.0, 38.0);
    s.arc("openings", O, 126.8, 8.0, 38.0);
    for ang in [8.0, 15.5, 23.0, 30.5, 38.0, 46.0] {
        s.line("openings", polar(O, 125.2, ang), polar(O, 126.8, ang));
    }
    // Three circular roof light wells in the reading-wing aisle (r = 112).
    for ang in [-20.0, -14.0, -8.0] {
        let c = polar(O, 112.0, ang);
        s.circle("openings", c, 4.2);
        s.circle("openings", c, 3.0);
        s.text_c("notes", c, 2.0, "LW");
    }

    // ------------------------------------------------------------- water ---
    // Curved reflecting pool in the courtyard: annular band r 78..92 over
    // -23..-7 degrees, with two ripple arcs kept clear of the rotated label.
    s.arc("water", O, 92.0, -23.0, 16.0);
    s.arc("water", O, 78.0, -23.0, 16.0);
    s.line("water", polar(O, 78.0, -23.0), polar(O, 92.0, -23.0));
    s.line("water", polar(O, 78.0, -7.0), polar(O, 92.0, -7.0));
    s.arc("water", O, 81.2, -21.0, 12.0);
    s.arc("water", O, 89.3, -21.0, 12.0);

    // --------------------------------------------------------- furniture ---
    // Fan-hall seating: six concentric rows in two blocks flanking the aisle.
    for r in [50.0, 62.0, 74.0, 86.0, 98.0, 110.0] {
        s.arc("furniture", O, r, 3.0, 14.0);
        s.arc("furniture", O, r, 37.0, 14.0);
    }
    // Aisle edge lines.
    s.line("furniture", polar(O, 34.0, 19.0), polar(O, 121.0, 19.0));
    s.line("furniture", polar(O, 34.0, 35.0), polar(O, 121.0, 35.0));
    // Reading-wing curved shelving (two concentric pairs of arcs).
    for r in [118.0, 121.0, 136.0, 139.0] {
        s.arc("furniture", O, r, -22.0, 16.0);
    }
    // Four round reading tables in the middle aisle (r = 128.5).
    for ang in [-21.5, -16.5, -11.5, -6.5] {
        s.circle("furniture", polar(O, 128.5, ang), 3.2);
    }

    // -------------------------------------------------------------- grid ---
    // Five radial setting-out axes: the wing end walls (-24, -4), the fan
    // hall's lower wall (0), its centre aisle (27) and upper wall (54).
    let axes = [-24.0, -4.0, 0.0, 27.0, 54.0];
    for (i, &ang) in axes.iter().enumerate() {
        s.line("grid", polar(O, 6.0, ang), polar(O, 156.0, ang));
        let c = polar(O, 160.2, ang);
        bubble(&mut s, c, 3.8, &(i + 1).to_string(), 2.7);
    }
    // Courtyard paving joints (concentric arcs around the hub).
    for r in [30.0, 48.0, 62.0] {
        s.arc("grid", O, r, -23.0, 18.0);
    }
    // Entry walk from the south up to the hub opening (11 mm wide).
    s.line("grid", (102.5, 74.0), (102.5, 104.0));
    s.line("grid", (113.5, 74.0), (113.5, 104.0));
    s.line("grid", (102.5, 84.0), (113.5, 84.0));
    s.line("grid", (102.5, 94.0), (113.5, 94.0));

    // ------------------------------------------------------------- notes ---
    s.text_c("notes", O, 2.4, "FOYER");
    s.text_rot("notes", polar(O, 21.0, 31.2), 2.3, 31.2, "STAGE");
    s.text_rot(
        "notes",
        polar(O, 40.5, 29.0),
        2.8,
        29.0,
        "FAN HALL · AUDITORIUM",
    );
    s.text_rot("notes", polar(O, 40.0, -22.5), 2.4, 67.5, "COURTYARD");
    s.text_rot(
        "notes",
        polar(O, 85.5, -21.5),
        2.2,
        68.5,
        "REFLECTING POOL",
    );
    s.text_rot("notes", polar(O, 142.5, -22.0), 2.6, 68.0, "READING WING");
    s.text("notes", (117.0, 88.0), 2.6, "ENTRY");
    arrow(&mut s, "notes", (108.0, 82.0), (108.0, 110.0), 2.6);
    // North arrow, top-left.
    arrow(&mut s, "notes", (28.0, 244.0), (28.0, 258.0), 2.6);
    s.text_c("notes", (28.0, 263.0), 3.0, "N");

    let notes = NOTES;
    let meta = crate::sheet::Meta {
        number: "05",
        slug: "aalto-fan-courtyard",
        architect: "Alvar Aalto",
        short: "Alvar Aalto",
        theme: "FAN HALL · RADIATING SEATING · CURVED READING WING · WEDGE COURTYARD · LIGHT WELLS",
        notes: &notes,
    };
    s.finish(&meta, derived.unwrap_or(0))
}
