//! Deterministic ASCII DXF fixture for the `dxf_vector_loop` scenario.
//!
//! DXF coordinates are millimetres; `scarpa-sense dxf` converts to integer
//! micrometres (×1000). Fixture layout (all on A3 paper, origin bottom-left):
//!
//! - WALLS: LINE (10,10)-(110,10)      rail, 100 mm
//! - WALLS: LINE (60,0)-(60,100)       riser, 100 mm, crosses rail at (60,10) proper
//! - WALLS: LINE (110,10)-(110,40)     edge, 30 mm, endpoint touch with rail at (110,10)
//! - WALLS: LWPOLYLINE closed (150,20),(210,20),(210,70),(150,70)
//!          rectangle 60×50 mm, perimeter 220 mm, area 3000 mm²
//! - ARCS:  ARC center (150,120), r=30 mm, start 0°, end 90° (sweep 90°)
//! - COLUMNS: CIRCLE center (250,60), r=15 mm
//! - TEXT:  TEXT at (150,100), height 3.5 mm, rotation 0°, "KITCHEN"
//!
//! Entity-entity intersections: rail×riser proper at (60,10); rail×edge
//! endpoint at (110,10). No other entity pairs touch.

struct DxfWriter {
    out: String,
}

impl DxfWriter {
    fn new() -> Self {
        DxfWriter { out: String::new() }
    }

    fn g(&mut self, code: i32, value: &str) {
        self.out.push_str(&code.to_string());
        self.out.push('\n');
        self.out.push_str(value);
        self.out.push('\n');
    }

    fn layer_table_entry(&mut self, name: &str, color: i32) {
        self.g(0, "LAYER");
        self.g(2, name);
        self.g(70, "0");
        self.g(62, &color.to_string());
        self.g(6, "CONTINUOUS");
    }

    fn finish(self) -> String {
        self.out
    }
}

/// Render the ASCII DXF fixture. Byte-identical on every call.
pub fn fixture_dxf() -> String {
    let mut d = DxfWriter::new();

    // HEADER
    d.g(0, "SECTION");
    d.g(2, "HEADER");
    d.g(9, "$ACADVER");
    d.g(1, "AC1015");
    d.g(9, "$INSUNITS");
    d.g(70, "4"); // millimetres
    d.g(0, "ENDSEC");

    // TABLES: LAYER table with 0 + four named layers.
    d.g(0, "SECTION");
    d.g(2, "TABLES");
    d.g(0, "TABLE");
    d.g(2, "LAYER");
    d.g(70, "5");
    d.layer_table_entry("0", 7);
    d.layer_table_entry("WALLS", 1);
    d.layer_table_entry("ARCS", 3);
    d.layer_table_entry("COLUMNS", 4);
    d.layer_table_entry("TEXT", 2);
    d.g(0, "ENDTAB");
    d.g(0, "ENDSEC");

    // ENTITIES
    d.g(0, "SECTION");
    d.g(2, "ENTITIES");

    // 1. LINE rail (10,10)-(110,10)
    d.g(0, "LINE");
    d.g(8, "WALLS");
    d.g(10, "10.0");
    d.g(20, "10.0");
    d.g(11, "110.0");
    d.g(21, "10.0");

    // 2. LINE riser (60,0)-(60,100)
    d.g(0, "LINE");
    d.g(8, "WALLS");
    d.g(10, "60.0");
    d.g(20, "0.0");
    d.g(11, "60.0");
    d.g(21, "100.0");

    // 3. LINE edge (110,10)-(110,40)
    d.g(0, "LINE");
    d.g(8, "WALLS");
    d.g(10, "110.0");
    d.g(20, "10.0");
    d.g(11, "110.0");
    d.g(21, "40.0");

    // 4. LWPOLYLINE closed rectangle (150,20)-(210,20)-(210,70)-(150,70)
    d.g(0, "LWPOLYLINE");
    d.g(8, "WALLS");
    d.g(90, "4");
    d.g(70, "1"); // closed
    d.g(10, "150.0");
    d.g(20, "20.0");
    d.g(10, "210.0");
    d.g(20, "20.0");
    d.g(10, "210.0");
    d.g(20, "70.0");
    d.g(10, "150.0");
    d.g(20, "70.0");

    // 5. ARC center (150,120) r=30, start 0°, end 90°
    d.g(0, "ARC");
    d.g(8, "ARCS");
    d.g(10, "150.0");
    d.g(20, "120.0");
    d.g(40, "30.0");
    d.g(50, "0.0");
    d.g(51, "90.0");

    // 6. CIRCLE center (250,60) r=15
    d.g(0, "CIRCLE");
    d.g(8, "COLUMNS");
    d.g(10, "250.0");
    d.g(20, "60.0");
    d.g(40, "15.0");

    // 7. TEXT at (150,100), height 3.5, rotation 0, "KITCHEN"
    d.g(0, "TEXT");
    d.g(8, "TEXT");
    d.g(10, "150.0");
    d.g(20, "100.0");
    d.g(40, "3.5");
    d.g(1, "KITCHEN");
    d.g(50, "0.0");

    d.g(0, "ENDSEC");
    d.g(0, "EOF");

    d.finish()
}

/// Minimal ASCII DXF with one supported LINE on WALLS and one unsupported
/// INSERT block reference. The sensor must exit 0, emit its deterministic
/// skipped-entity warning on stderr, and keep the LINE in the sensed output.
pub fn fixture_dxf_with_insert() -> String {
    let mut d = DxfWriter::new();
    d.g(0, "SECTION");
    d.g(2, "HEADER");
    d.g(9, "$ACADVER");
    d.g(1, "AC1015");
    d.g(9, "$INSUNITS");
    d.g(70, "4");
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "TABLES");
    d.g(0, "TABLE");
    d.g(2, "LAYER");
    d.g(70, "2");
    d.layer_table_entry("0", 7);
    d.layer_table_entry("WALLS", 1);
    d.g(0, "ENDTAB");
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "ENTITIES");

    // Supported LINE rail (10,10)-(110,10) on WALLS.
    d.g(0, "LINE");
    d.g(8, "WALLS");
    d.g(10, "10.0");
    d.g(20, "10.0");
    d.g(11, "110.0");
    d.g(21, "10.0");

    // Unsupported INSERT (block reference) on WALLS: skipped with warning.
    d.g(0, "INSERT");
    d.g(8, "WALLS");
    d.g(2, "DOOR");
    d.g(10, "50.0");
    d.g(20, "50.0");

    d.g(0, "ENDSEC");
    d.g(0, "EOF");
    d.finish()
}

/// Minimal ASCII DXF with a single full-turn ARC (start angle == end angle =
/// 45° after normalisation, sweep 360°). The sensor must emit a `circle`, not
/// an arc with an invalid full-turn sweep (`0 < |sweep_mdeg| < 360000`).
pub fn fixture_full_turn_arc_dxf() -> String {
    let mut d = DxfWriter::new();
    d.g(0, "SECTION");
    d.g(2, "HEADER");
    d.g(9, "$ACADVER");
    d.g(1, "AC1015");
    d.g(9, "$INSUNITS");
    d.g(70, "4");
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "TABLES");
    d.g(0, "TABLE");
    d.g(2, "LAYER");
    d.g(70, "2");
    d.layer_table_entry("0", 7);
    d.layer_table_entry("ARCS", 3);
    d.g(0, "ENDTAB");
    d.g(0, "ENDSEC");

    d.g(0, "SECTION");
    d.g(2, "ENTITIES");

    // Full-turn ARC on ARCS: center (150,120), r=30, start 45°, end 45°.
    d.g(0, "ARC");
    d.g(8, "ARCS");
    d.g(10, "150.0");
    d.g(20, "120.0");
    d.g(40, "30.0");
    d.g(50, "45.0");
    d.g(51, "45.0");

    d.g(0, "ENDSEC");
    d.g(0, "EOF");
    d.finish()
}

/// Count occurrences of a complete group-code pair (`code\nvalue\n`).
pub fn count_group_pair(dxf: &str, code: i32, value: &str) -> usize {
    let needle = format!("{}\n{}\n", code, value);
    let padded = format!("\n{}", dxf);
    padded.match_indices(&needle).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_is_deterministic_and_has_expected_entities() {
        let a = fixture_dxf();
        let b = fixture_dxf();
        assert_eq!(a, b);
        assert!(a.ends_with("0\nEOF\n"));
        assert_eq!(count_group_pair(&a, 0, "SECTION"), 3);
        assert_eq!(count_group_pair(&a, 0, "LINE"), 3);
        assert_eq!(count_group_pair(&a, 0, "LWPOLYLINE"), 1);
        assert_eq!(count_group_pair(&a, 0, "ARC"), 1);
        assert_eq!(count_group_pair(&a, 0, "CIRCLE"), 1);
        assert_eq!(count_group_pair(&a, 0, "TEXT"), 1);
        assert_eq!(count_group_pair(&a, 2, "LAYER"), 1); // TABLE name, not entries
    }

    #[test]
    fn fixture_carries_layers_and_text() {
        let dxf = fixture_dxf();
        for layer in ["0", "WALLS", "ARCS", "COLUMNS", "TEXT"] {
            assert!(dxf.contains(&format!("2\n{}\n", layer)), "missing layer {}", layer);
        }
        assert!(dxf.contains("1\nKITCHEN\n"));
        assert!(dxf.contains("$ACADVER\n1\nAC1015\n"));
        assert!(dxf.contains("LWPOLYLINE\n8\nWALLS\n90\n4\n70\n1\n"));
    }

    #[test]
    fn skipped_insert_fixture_is_deterministic_and_has_one_insert() {
        let a = fixture_dxf_with_insert();
        let b = fixture_dxf_with_insert();
        assert_eq!(a, b);
        assert!(a.ends_with("0\nEOF\n"));
        assert_eq!(count_group_pair(&a, 0, "LINE"), 1);
        assert_eq!(count_group_pair(&a, 0, "INSERT"), 1);
        assert_eq!(count_group_pair(&a, 0, "ARC"), 0);
        assert_eq!(count_group_pair(&a, 0, "CIRCLE"), 0);
        assert!(a.contains("INSERT\n8\nWALLS\n2\nDOOR\n"));
    }

    #[test]
    fn full_turn_arc_fixture_has_equal_start_and_end_angles() {
        let a = fixture_full_turn_arc_dxf();
        let b = fixture_full_turn_arc_dxf();
        assert_eq!(a, b);
        assert!(a.ends_with("0\nEOF\n"));
        assert_eq!(count_group_pair(&a, 0, "ARC"), 1);
        assert_eq!(count_group_pair(&a, 0, "CIRCLE"), 0);
        assert!(a.contains("ARC\n8\nARCS\n10\n150.0\n20\n120.0\n40\n30.0\n50\n45.0\n51\n45.0\n"));
    }
}
