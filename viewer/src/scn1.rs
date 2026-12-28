//! SCN1 — the packed view-draw buffer (see `src/scene_pack.blood`).
//!
//! The Rust backend validates every count, offset and index before it trusts
//! a byte (magic `SCN1`, version 1, header 160 bytes, FNV-1a 64 checksum over
//! the payload, sections exactly covering `total_bytes`). Positions arrive as
//! integer micrometres relative to `origin_um`; the backend subtracts nothing
//! more and converts `rel_um as f64 / 1e6` to f32 metres for the GPU.

pub const HEADER_BYTES: usize = 160;
pub const NO_MATERIAL: u32 = 0xFFFF_FFFF;
pub const MAGIC: [u8; 4] = *b"SCN1";

fn rd_u32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn rd_i32(b: &[u8], at: usize) -> i32 {
    rd_u32(b, at) as i32
}
fn rd_u64(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3], b[at + 4], b[at + 5], b[at + 6], b[at + 7]])
}
fn rd_i64(b: &[u8], at: usize) -> i64 {
    rd_u64(b, at) as i64
}

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 14_695_981_039_346_656_037;
    for &x in bytes {
        h = (h ^ x as u64).wrapping_mul(1_099_511_628_211);
    }
    h
}

#[derive(Clone, Debug)]
pub struct Item {
    pub item_id: String,
    pub entity_id: String,
    /// Material id; `None` when the item has no evaluated material mapping.
    pub material_id: Option<String>,
    pub colour: [u8; 4],
    pub tri_start: u32,
    pub tri_count: u32,
    pub edge_start: u32,
    pub edge_count: u32,
    pub layer_index: i32,
    pub face_group: u8,
    pub role: u8,
    pub is_polygon: bool,
    pub normal_milli: [i64; 3],
}

#[derive(Clone, Debug)]
pub struct Tri {
    pub v: [u32; 3],
    pub item: u32,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    pub item: u32,
    /// 0 = hard outline, 1 = smooth seam (neighbour normal in `seam_milli`).
    pub kind: u8,
    pub seam_milli: [i64; 3],
}

#[derive(Clone, Debug)]
pub struct Scn1 {
    pub origin_um: [i64; 3],
    pub origin_m: [f64; 3],
    /// Vertex positions in metres relative to the origin (exact `rel_um / 1e6`).
    pub rel_m: Vec<[f64; 3]>,
    pub triangles: Vec<Tri>,
    pub edges: Vec<Edge>,
    pub items: Vec<Item>,
    pub materials: Vec<String>,
    pub colours: Vec<[u8; 4]>,
    pub total_bytes: usize,
    pub checksum: u64,
}

impl Scn1 {
    /// Parse and strictly validate one SCN1 v1 buffer.
    pub fn parse(bytes: &[u8]) -> Result<Scn1, String> {
        if bytes.len() < HEADER_BYTES {
            return Err(format!("SCN1 header truncated: {} bytes", bytes.len()));
        }
        if bytes[0..4] != MAGIC {
            return Err("SCN1 magic mismatch".to_string());
        }
        let version = rd_u32(bytes, 4);
        if version != 1 {
            return Err(format!("SCN1 version {version} unsupported"));
        }
        let flags = rd_u32(bytes, 8);
        if flags != 0 {
            return Err(format!("SCN1 flags {flags} unsupported"));
        }
        let header = rd_u32(bytes, 12) as usize;
        if header != HEADER_BYTES {
            return Err(format!("SCN1 header_bytes {header} != {HEADER_BYTES}"));
        }
        let vertex_count = rd_u32(bytes, 16) as usize;
        let triangle_count = rd_u32(bytes, 20) as usize;
        let edge_count = rd_u32(bytes, 24) as usize;
        let item_count = rd_u32(bytes, 28) as usize;
        let material_count = rd_u32(bytes, 32) as usize;
        let colour_count = rd_u32(bytes, 36) as usize;
        let string_count = rd_u32(bytes, 40) as usize;
        if rd_u32(bytes, 44) != 0 {
            return Err("SCN1 reserved header field is not zero".to_string());
        }
        let origin_um = [rd_i64(bytes, 48), rd_i64(bytes, 56), rd_i64(bytes, 64)];
        let vertices_off = rd_u64(bytes, 72) as usize;
        let triangles_off = rd_u64(bytes, 80) as usize;
        let edges_off = rd_u64(bytes, 88) as usize;
        let items_off = rd_u64(bytes, 96) as usize;
        let materials_off = rd_u64(bytes, 104) as usize;
        let strings_off = rd_u64(bytes, 112) as usize;
        let colours_off = rd_u64(bytes, 120) as usize;
        let total = rd_u64(bytes, 128) as usize;
        let checksum = rd_u64(bytes, 136);
        if total != bytes.len() {
            return Err(format!("SCN1 total_bytes {total} != buffer length {}", bytes.len()));
        }
        let expect_vertices = HEADER_BYTES;
        let expect_triangles = expect_vertices + vertex_count * 24;
        let expect_edges = expect_triangles + triangle_count * 16;
        let expect_items = expect_edges + edge_count * 40;
        let expect_materials = expect_items + item_count * 64;
        let expect_strings = expect_materials + material_count * 4;
        let expect_colours = expect_strings; // strings are variable; checked below
        if vertices_off != expect_vertices
            || triangles_off != expect_triangles
            || edges_off != expect_edges
            || items_off != expect_items
            || materials_off != expect_materials
            || strings_off != expect_strings
        {
            return Err("SCN1 section offsets are not the canonical contiguous layout".to_string());
        }
        if colours_off < expect_colours || colours_off > total {
            return Err("SCN1 colours offset out of range".to_string());
        }
        if total.checked_sub(colours_off).is_none() || colours_off + colour_count * 4 != total {
            return Err("SCN1 colours section does not end at total_bytes".to_string());
        }
        let payload = &bytes[HEADER_BYTES..total];
        let actual = fnv1a64(payload);
        if actual != checksum {
            return Err(format!("SCN1 checksum mismatch: header {checksum:016x} != computed {actual:016x}"));
        }
        // Strings: walk exactly to colours_off; decode UTF-8.
        let mut strings: Vec<String> = Vec::with_capacity(string_count);
        let mut at = strings_off;
        for _ in 0..string_count {
            if at + 4 > colours_off {
                return Err("SCN1 strings section overruns colours_offset".to_string());
            }
            let len = rd_u32(bytes, at) as usize;
            at += 4;
            if at + len > colours_off {
                return Err("SCN1 string length overruns colours_offset".to_string());
            }
            let s = std::str::from_utf8(&bytes[at..at + len]).map_err(|_| "SCN1 string is not valid UTF-8".to_string())?;
            strings.push(s.to_string());
            at += len;
        }
        if at != colours_off {
            return Err(format!("SCN1 strings section ends at {at}, colours_offset is {colours_off}"));
        }
        let mut colours: Vec<[u8; 4]> = Vec::with_capacity(colour_count);
        for i in 0..colour_count {
            let c = colours_off + i * 4;
            colours.push([bytes[c], bytes[c + 1], bytes[c + 2], bytes[c + 3]]);
        }
        let mut materials: Vec<String> = Vec::with_capacity(material_count);
        for i in 0..material_count {
            let si = rd_u32(bytes, materials_off + i * 4) as usize;
            if si >= strings.len() {
                return Err("SCN1 material string index out of range".to_string());
            }
            materials.push(strings[si].clone());
        }
        let mut rel_m: Vec<[f64; 3]> = Vec::with_capacity(vertex_count);
        for i in 0..vertex_count {
            let p = vertices_off + i * 24;
            let x = rd_i64(bytes, p);
            let y = rd_i64(bytes, p + 8);
            let z = rd_i64(bytes, p + 16);
            rel_m.push([x as f64 / 1_000_000.0, y as f64 / 1_000_000.0, z as f64 / 1_000_000.0]);
        }
        let mut triangles: Vec<Tri> = Vec::with_capacity(triangle_count);
        for i in 0..triangle_count {
            let p = triangles_off + i * 16;
            let v0 = rd_u32(bytes, p);
            let v1 = rd_u32(bytes, p + 4);
            let v2 = rd_u32(bytes, p + 8);
            let item = rd_u32(bytes, p + 12);
            if v0 as usize >= vertex_count || v1 as usize >= vertex_count || v2 as usize >= vertex_count {
                return Err(format!("SCN1 triangle {i} references a vertex out of range"));
            }
            if item as usize >= item_count {
                return Err(format!("SCN1 triangle {i} references an item out of range"));
            }
            triangles.push(Tri { v: [v0, v1, v2], item });
        }
        let mut edges: Vec<Edge> = Vec::with_capacity(edge_count);
        for i in 0..edge_count {
            let p = edges_off + i * 40;
            let a = rd_u32(bytes, p);
            let b = rd_u32(bytes, p + 4);
            let item = rd_u32(bytes, p + 8);
            let kind = bytes[p + 12];
            if a as usize >= vertex_count || b as usize >= vertex_count {
                return Err(format!("SCN1 edge {i} references a vertex out of range"));
            }
            if item as usize >= item_count {
                return Err(format!("SCN1 edge {i} references an item out of range"));
            }
            if kind > 1 {
                return Err(format!("SCN1 edge {i} has kind {kind} (only 0 hard, 1 smooth seam)"));
            }
            edges.push(Edge { a, b, item, kind, seam_milli: [rd_i64(bytes, p + 16), rd_i64(bytes, p + 24), rd_i64(bytes, p + 32)] });
        }
        let mut items: Vec<Item> = Vec::with_capacity(item_count);
        for i in 0..item_count {
            let p = items_off + i * 64;
            let item_str = rd_u32(bytes, p) as usize;
            let entity_str = rd_u32(bytes, p + 4) as usize;
            let mat_index = rd_u32(bytes, p + 8);
            let colour_index = rd_u32(bytes, p + 12) as usize;
            let tri_start = rd_u32(bytes, p + 16);
            let tri_count = rd_u32(bytes, p + 20);
            let edge_start = rd_u32(bytes, p + 24);
            let item_edge_count = rd_u32(bytes, p + 28);
            let layer_index = rd_i32(bytes, p + 32);
            let face_group = bytes[p + 36];
            let role = bytes[p + 37];
            let is_polygon = bytes[p + 38];
            let normal_milli = [rd_i64(bytes, p + 40), rd_i64(bytes, p + 48), rd_i64(bytes, p + 56)];
            if item_str >= strings.len() || entity_str >= strings.len() {
                return Err(format!("SCN1 item {i} string index out of range"));
            }
            if colour_index >= colours.len() {
                return Err(format!("SCN1 item {i} colour index out of range"));
            }
            if face_group > 5 {
                return Err(format!("SCN1 item {i} face_group {face_group} out of range"));
            }
            if role > 5 {
                return Err(format!("SCN1 item {i} role {role} out of range"));
            }
            if is_polygon > 1 {
                return Err(format!("SCN1 item {i} is_polygon {is_polygon} out of range"));
            }
            if (tri_start as usize + tri_count as usize) > triangle_count {
                return Err(format!("SCN1 item {i} triangle range out of bounds"));
            }
            if (edge_start as usize + item_edge_count as usize) > edge_count {
                return Err(format!("SCN1 item {i} edge range out of bounds"));
            }
            let material_id = if mat_index == NO_MATERIAL {
                None
            } else if (mat_index as usize) < materials.len() {
                Some(materials[mat_index as usize].clone())
            } else {
                return Err(format!("SCN1 item {i} material index out of range"));
            };
            items.push(Item {
                item_id: strings[item_str].clone(),
                entity_id: strings[entity_str].clone(),
                material_id,
                colour: colours[colour_index],
                tri_start,
                tri_count,
                edge_start,
                edge_count: item_edge_count,
                layer_index,
                face_group,
                role,
                is_polygon: is_polygon == 1,
                normal_milli,
            });
        }
        // Item triangle/edge ranges must partition the sections in item order
        // (the packer's contract); accept any non-overlapping partition.
        let mut tri_next = 0u32;
        let mut edge_next = 0u32;
        for (i, it) in items.iter().enumerate() {
            if it.tri_start != tri_next {
                return Err(format!("SCN1 item {i} triangle_start {} is not {tri_next}", it.tri_start));
            }
            tri_next += it.tri_count;
            if it.edge_start != edge_next {
                return Err(format!("SCN1 item {i} edge_start {} is not {edge_next}", it.edge_start));
            }
            edge_next += it.edge_count;
        }
        if tri_next as usize != triangle_count || edge_next as usize != edge_count {
            return Err("SCN1 item ranges do not cover every triangle/edge".to_string());
        }
        Ok(Scn1 {
            origin_um,
            origin_m: [origin_um[0] as f64 / 1e6, origin_um[1] as f64 / 1e6, origin_um[2] as f64 / 1e6],
            rel_m,
            triangles,
            edges,
            items,
            materials,
            colours,
            total_bytes: total,
            checksum,
        })
    }

    pub fn world_m(&self, v: u32) -> [f64; 3] {
        let r = self.rel_m[v as usize];
        [self.origin_m[0] + r[0], self.origin_m[1] + r[1], self.origin_m[2] + r[2]]
    }
}

pub fn face_group_name(code: u8) -> &'static str {
    match code {
        0 => "Datum",
        1 => "Opposite",
        2 => "Cut",
        3 => "Top",
        4 => "Bottom",
        _ => "End",
    }
}

pub fn role_name(code: u8) -> &'static str {
    match code {
        0 => "surface-face",
        1 => "section-layer",
        2 => "projected-field",
        3 => "neutral-unmapped",
        4 => "beyond-cut",
        _ => "cut-poche",
    }
}

pub fn is_cut_role(code: u8) -> bool {
    code == 1 || code == 5
}

