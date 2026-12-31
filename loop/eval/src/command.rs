//! Helpers for the `scarpa.command/1` command-slice scenario:
//! SHA-256 / CRC-32C, typed `scarpa.command.result/1` parsing, strict command
//! catalog parsing, and a minimal SCMB v1 fixture encoder used to create a
//! plan with a locked layer (this slice has no CLI verb that sets `locked`).

use serde_json::Value;
use std::collections::BTreeSet;

pub const COMMAND_SCHEMA: &str = "scarpa.command/1";
pub const RESULT_SCHEMA: &str = "scarpa.command.result/1";

/// The nine v0 CLI commands exposed by the catalog.
pub const EXISTING_COMMANDS: [&str; 9] = [
    "import-sensed",
    "accept",
    "move",
    "add-line",
    "trim",
    "report",
    "render",
    "export-json",
    "commands",
];

/// The document commands added by the command slice, the curves slice
/// (`drawing.ellipse.create`, `drawing.spline.create`) and the schema-10
/// sheet/viewport slice (`sheet.create`, `sheet.viewport.*`); every
/// `drawing.*.create` gains optional `sheet_id` for paper-space entities.
pub const NEW_COMMANDS: [&str; 16] = [
    "layer.create",
    "drawing.line.create",
    "drawing.polyline.create",
    "drawing.arc.create",
    "drawing.circle.create",
    "drawing.ellipse.create",
    "drawing.spline.create",
    "drawing.text.create",
    "drawing.move",
    "drawing.erase",
    "drawing.accept",
    "drawing.trim",
    "sheet.create",
    "sheet.viewport.create",
    "sheet.viewport.set",
    "sheet.viewport.delete",
];

/// Total schema-10 catalog size: 9 v0 CLI commands + 12 drawing/layer
/// commands + layer.set / drawing.copy / drawing.rotate / drawing.extend /
/// drawing.offset / exec-batch + 4 sheet/viewport commands = 31.
pub const EXPECTED_CATALOG_COUNT: usize = 31;

/// Required/optional arg names per new command (the catalog's typed arg
/// entries must name each of these with the matching `required` flag).
pub const EXPECTED_NEW_ARGS: [(&str, &[(&str, bool)]); 16] = [
    (
        "layer.create",
        &[
            ("name", true),
            ("color", false),
            ("lineweight_mm", false),
            ("linetype", false),
        ],
    ),
    (
        "drawing.line.create",
        &[
            ("layer", true),
            ("a_um", true),
            ("b_um", true),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.polyline.create",
        &[
            ("layer", true),
            ("points_um", true),
            ("closed", false),
            ("bulges_mdeg", false),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.arc.create",
        &[
            ("layer", true),
            ("center_um", true),
            ("radius_um", true),
            ("start_mdeg", true),
            ("sweep_mdeg", true),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.circle.create",
        &[
            ("layer", true),
            ("center_um", true),
            ("radius_um", true),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.ellipse.create",
        &[
            ("layer", true),
            ("center_um", true),
            ("major_radius_um", true),
            ("minor_radius_um", true),
            ("rotation_mdeg", false),
            ("start_mdeg", false),
            ("sweep_mdeg", false),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.spline.create",
        &[
            ("layer", true),
            ("control_points_um", true),
            ("degree", false),
            ("closed", false),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.text.create",
        &[
            ("layer", true),
            ("position_um", true),
            ("height_um", true),
            ("text", true),
            ("rotation_mdeg", false),
            ("sheet_id", false),
        ],
    ),
    (
        "drawing.move",
        &[("id", true), ("dx_um", true), ("dy_um", true)],
    ),
    ("drawing.erase", &[("id", true)]),
    ("drawing.accept", &[("ids", false), ("all", false)]),
    (
        "drawing.trim",
        &[("target_id", true), ("cutter_id", true), ("pick_um", true)],
    ),
    (
        "sheet.create",
        &[
            ("id", true),
            ("name", false),
            ("width_um", false),
            ("height_um", false),
        ],
    ),
    (
        "sheet.viewport.create",
        &[
            ("sheet_id", true),
            ("id", true),
            ("center_um", true),
            ("width_um", true),
            ("height_um", true),
            ("model_center_um", true),
            ("scale_denominator", true),
            ("rotation_mdeg", false),
            ("locked", false),
        ],
    ),
    (
        "sheet.viewport.set",
        &[
            ("sheet_id", true),
            ("viewport_id", true),
            ("center_um", false),
            ("width_um", false),
            ("height_um", false),
            ("model_center_um", false),
            ("scale_denominator", false),
            ("rotation_mdeg", false),
            ("locked", false),
        ],
    ),
    (
        "sheet.viewport.delete",
        &[("sheet_id", true), ("viewport_id", true)],
    ),
];

// ---------------------------------------------------------------------------
// Hashing
// ---------------------------------------------------------------------------

/// SHA-256 (FIPS 180-4) of `data`, lowercase hex.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{:08x}", word));
    }
    out
}

/// True when `s` is 64 lowercase hex ASCII characters.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// CRC-32C (Castagnoli, reflected polynomial 0x82F6_3B78).
pub fn crc32c(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0x82F6_3B78 & mask);
        }
    }
    !crc
}

// ---------------------------------------------------------------------------
// scarpa.command.result/1
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub kind: String,
    pub id: String,
}

#[derive(Debug, Clone)]
pub struct ChangeRecord {
    pub command: String,
    pub args: Value,
    pub actor: Actor,
    pub mode: String,
    pub affected_ids: Vec<String>,
    pub before_sha256: String,
    pub after_sha256: String,
}

#[derive(Debug, Clone)]
pub struct CommandResultDoc {
    pub raw: Value,
    pub name: String,
    pub version: i64,
    pub actor: Actor,
    pub mode: String,
    pub result: Value,
    pub change: ChangeRecord,
    pub register: String,
}

fn req_obj<'a>(v: &'a Value, what: &str) -> Result<&'a Value, String> {
    if v.is_object() {
        Ok(v)
    } else {
        Err(format!("{}: expected JSON object", what))
    }
}

fn req_field<'a>(obj: &'a Value, key: &str, what: &str) -> Result<&'a Value, String> {
    obj.get(key)
        .ok_or_else(|| format!("{}: missing key `{}`", what, key))
}

fn req_str(obj: &Value, key: &str, what: &str) -> Result<String, String> {
    req_field(obj, key, what)?
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| format!("{}: key `{}` must be a string", what, key))
}

fn req_i64(obj: &Value, key: &str, what: &str) -> Result<i64, String> {
    let v = req_field(obj, key, what)?;
    if let Some(i) = v.as_i64() {
        return Ok(i);
    }
    if let Some(f) = v.as_f64() {
        if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
            return Ok(f as i64);
        }
    }
    Err(format!("{}: key `{}` must be an integer", what, key))
}

fn parse_actor(v: &Value, what: &str) -> Result<Actor, String> {
    req_obj(v, what)?;
    let kind = req_str(v, "kind", what)?;
    let id = req_str(v, "id", what)?;
    if !matches!(kind.as_str(), "human" | "agent" | "script") {
        return Err(format!(
            "{}: actor.kind `{}` is not human|agent|script",
            what, kind
        ));
    }
    if id.trim().is_empty() {
        return Err(format!("{}: actor.id is empty", what));
    }
    Ok(Actor { kind, id })
}

fn parse_sha_field(obj: &Value, key: &str, what: &str) -> Result<String, String> {
    let s = req_str(obj, key, what)?;
    if !is_sha256_hex(&s) {
        return Err(format!(
            "{}: key `{}` must be a 64-char lowercase hex sha256, got `{}`",
            what, key, s
        ));
    }
    Ok(s)
}

/// Parse a success result printed on stdout by `scarpa-loop exec`, validating
/// the contract shape (`scarpa.command.result/1`, `ok: true`, typed actor,
/// change record with 64-hex hashes, affected_ids strings, register string).
pub fn parse_command_result(stdout: &str) -> Result<CommandResultDoc, String> {
    let raw: Value = serde_json::from_str(stdout)
        .map_err(|e| format!("exec stdout is not parseable JSON: {}; stdout: {}", e, stdout.trim()))?;
    req_obj(&raw, "command result")?;
    let schema = req_str(&raw, "schema", "command result")?;
    if schema != RESULT_SCHEMA {
        return Err(format!(
            "command result schema expected `{}`, got `{}`",
            RESULT_SCHEMA, schema
        ));
    }
    let ok = req_field(&raw, "ok", "command result")?
        .as_bool()
        .ok_or_else(|| "command result: key `ok` must be a boolean".to_string())?;
    if !ok {
        return Err("command result: key `ok` is false on an exit-0 result".to_string());
    }
    let name = req_str(&raw, "name", "command result")?;
    if name.trim().is_empty() {
        return Err("command result: empty `name`".to_string());
    }
    let version = req_i64(&raw, "version", "command result")?;
    if version < 1 {
        return Err(format!("command result: version {} < 1", version));
    }
    let actor = parse_actor(req_field(&raw, "actor", "command result")?, "command result.actor")?;
    let mode = req_str(&raw, "mode", "command result")?;
    if mode != "preview" && mode != "commit" {
        return Err(format!(
            "command result: mode `{}` is not preview|commit",
            mode
        ));
    }
    let result = req_obj(req_field(&raw, "result", "command result")?, "command result.result")?;
    let change_v = req_obj(
        req_field(&raw, "change", "command result")?,
        "command result.change",
    )?;
    let change_command = req_str(change_v, "command", "command result.change")?;
    if change_command.trim().is_empty() {
        return Err("command result.change: empty `command`".to_string());
    }
    let args = req_obj(
        req_field(change_v, "args", "command result.change")?,
        "command result.change.args",
    )?;
    let change_actor = parse_actor(
        req_field(change_v, "actor", "command result.change")?,
        "command result.change.actor",
    )?;
    let change_mode = req_str(change_v, "mode", "command result.change")?;
    if change_mode != "preview" && change_mode != "commit" {
        return Err(format!(
            "command result.change: mode `{}` is not preview|commit",
            change_mode
        ));
    }
    let affected_v = req_field(change_v, "affected_ids", "command result.change")?;
    let affected_arr = affected_v
        .as_array()
        .ok_or_else(|| "command result.change: `affected_ids` must be an array".to_string())?;
    let mut affected_ids = Vec::with_capacity(affected_arr.len());
    for (i, item) in affected_arr.iter().enumerate() {
        let id = item.as_str().ok_or_else(|| {
            format!(
                "command result.change.affected_ids[{}] must be a string",
                i
            )
        })?;
        if id.trim().is_empty() {
            return Err(format!(
                "command result.change.affected_ids[{}] is empty",
                i
            ));
        }
        affected_ids.push(id.to_string());
    }
    let before_sha256 = parse_sha_field(
        change_v,
        "before_sha256",
        "command result.change",
    )?;
    let after_sha256 = parse_sha_field(change_v, "after_sha256", "command result.change")?;
    let register = req_str(&raw, "register", "command result")?;
    if register.trim().is_empty() {
        return Err("command result: `register` is empty".to_string());
    }
    Ok(CommandResultDoc {
        raw: raw.clone(),
        name,
        version,
        actor,
        mode,
        result: result.clone(),
        change: ChangeRecord {
            command: change_command,
            args: args.clone(),
            actor: change_actor,
            mode: change_mode,
            affected_ids,
            before_sha256,
            after_sha256,
        },
        register,
    })
}

fn marker_int(register: &str, marker: &str) -> Result<i64, String> {
    let idx = register
        .find(marker)
        .ok_or_else(|| format!("result register lacks `{}`: {}", marker.trim(), register))?;
    let after = &register[idx + marker.len()..];
    let num: String = after
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if num.is_empty() || num == "-" {
        return Err(format!(
            "result register `{}` is not followed by an integer: {}",
            marker.trim(),
            register
        ));
    }
    num.parse::<i64>()
        .map_err(|_| format!("result register invalid integer `{}` after `{}`", num, marker.trim()))
}

/// Validate the honesty register string in a result: FACTS 0, ESTIMATES 0,
/// DERIVED present, PROPOSED equals `expected_proposed`, and `not claimed`
/// lists at least one item.
pub fn validate_result_register(register: &str, expected_proposed: i64) -> Result<(), String> {
    let facts = marker_int(register, "FACTS ")?;
    let derived = marker_int(register, "DERIVED ")?;
    let estimates = marker_int(register, "ESTIMATES ")?;
    let proposed = marker_int(register, "PROPOSED ")?;
    if facts != 0 {
        return Err(format!(
            "result register FACTS {} != 0: {}",
            facts, register
        ));
    }
    if estimates != 0 {
        return Err(format!(
            "result register ESTIMATES {} != 0: {}",
            estimates, register
        ));
    }
    if proposed != expected_proposed {
        return Err(format!(
            "result register PROPOSED {} != expected {}: {}",
            proposed, expected_proposed, register
        ));
    }
    if derived < 0 {
        return Err(format!(
            "result register DERIVED {} is negative: {}",
            derived, register
        ));
    }
    let nc_idx = register
        .find("not claimed")
        .ok_or_else(|| format!("result register lacks `not claimed`: {}", register))?;
    let mut nc = register[nc_idx + "not claimed".len()..].trim_start();
    if let Some(rest) = nc.strip_prefix(':') {
        nc = rest;
    }
    let items: Vec<&str> = nc
        .split(',')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() {
        return Err(format!(
            "result register `not claimed` list is empty: {}",
            register
        ));
    }
    Ok(())
}

/// Return a copy of a parsed result with the top-level and change-record
/// actor fields removed (used for human/agent parity comparison).
pub fn result_without_actor(doc: &CommandResultDoc) -> Result<Value, String> {
    let mut v = doc.raw.clone();
    let obj = v
        .as_object_mut()
        .ok_or_else(|| "command result is not an object".to_string())?;
    obj.remove("actor");
    let change = obj
        .get_mut("change")
        .and_then(|c| c.as_object_mut())
        .ok_or_else(|| "command result has no change object".to_string())?;
    change.remove("actor");
    Ok(v)
}

/// Build a `scarpa.command/1` envelope JSON value.
pub fn make_envelope(
    name: &str,
    version: i64,
    actor_kind: &str,
    actor_id: &str,
    mode: &str,
    args: Value,
) -> Value {
    serde_json::json!({
        "schema": COMMAND_SCHEMA,
        "actor": { "kind": actor_kind, "id": actor_id },
        "mode": mode,
        "name": name,
        "version": version,
        "args": args
    })
}

// ---------------------------------------------------------------------------
// Command catalog
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogArg {
    pub name: String,
    pub ty: String,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    pub name: String,
    pub version: i64,
    pub summary: String,
    pub description: String,
    pub args: Vec<CatalogArg>,
    pub mutates: String,
    pub undoable: bool,
    pub requires_confirm: bool,
    pub aliases: Vec<String>,
}

/// Strictly parse `scarpa-loop commands --json`. Accepts a top-level array or
/// an object wrapping `commands`/`catalog`, and validates every catalog entry's
/// typed arg objects and required metadata fields.
pub fn parse_command_catalog_full(text: &str) -> Result<Vec<CatalogEntry>, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| format!("commands --json is not valid JSON: {}", e))?;
    let items = match &value {
        Value::Array(items) => items.as_slice(),
        Value::Object(obj) => {
            if let Some(Value::Array(items)) = obj.get("commands") {
                items.as_slice()
            } else if let Some(Value::Array(items)) = obj.get("catalog") {
                items.as_slice()
            } else {
                return Err(
                    "commands --json: expected a JSON array or an object with a `commands` array"
                        .to_string(),
                );
            }
        }
        _ => return Err("commands --json: top-level JSON must be an array or object".to_string()),
    };
    if items.is_empty() {
        return Err("commands --json: catalog is empty".to_string());
    }
    let mut out = Vec::with_capacity(items.len());
    let mut seen = BTreeSet::new();
    for (i, item) in items.iter().enumerate() {
        let what = format!("commands --json: command[{}]", i);
        req_obj(item, &what)?;
        let name = req_str(item, "name", &what)?;
        if name.trim().is_empty() {
            return Err(format!("{}: empty `name`", what));
        }
        if !seen.insert(name.clone()) {
            return Err(format!("commands --json: duplicate command name `{}`", name));
        }
        let version = req_i64(item, "version", &what)?;
        if version < 1 {
            return Err(format!("{} ({}): version {} < 1", what, name, version));
        }
        let summary = req_str(item, "summary", &what)?;
        if summary.trim().is_empty() {
            return Err(format!("{} ({}): empty summary", what, name));
        }
        let description = req_str(item, "description", &what)?;
        if description.trim().is_empty() {
            return Err(format!("{} ({}): empty description", what, name));
        }
        let args_v = req_field(item, "args", &what)?;
        let args_arr = args_v
            .as_array()
            .ok_or_else(|| format!("{} ({}): `args` must be an array", what, name))?;
        let mut args = Vec::with_capacity(args_arr.len());
        let mut arg_names = BTreeSet::new();
        for (j, av) in args_arr.iter().enumerate() {
            let awhat = format!("{} ({}).args[{}]", what, name, j);
            req_obj(av, &awhat)?;
            let an = req_str(av, "name", &awhat)?;
            if an.trim().is_empty() {
                return Err(format!("{}: empty arg name", awhat));
            }
            if !arg_names.insert(an.clone()) {
                return Err(format!("{}: duplicate arg name `{}`", what, an));
            }
            let ty = req_str(av, "type", &awhat)?;
            if ty.trim().is_empty() {
                return Err(format!("{}: arg `{}` has empty `type`", awhat, an));
            }
            let required = req_field(av, "required", &awhat)?
                .as_bool()
                .ok_or_else(|| format!("{}: arg `{}` `required` must be a boolean", awhat, an))?;
            args.push(CatalogArg {
                name: an,
                ty,
                required,
            });
        }
        let mutates = req_str(item, "mutates", &what)?;
        if mutates != "document" && mutates != "none" {
            return Err(format!(
                "{} ({}): mutates `{}` is not document|none",
                what, name, mutates
            ));
        }
        let undoable = req_field(item, "undoable", &what)?
            .as_bool()
            .ok_or_else(|| format!("{} ({}): `undoable` must be a boolean", what, name))?;
        if undoable {
            return Err(format!(
                "{} ({}): undoable must be false in schema 10 (no history section yet)",
                what, name
            ));
        }
        let requires_confirm = req_field(item, "requires_confirm", &what)?
            .as_bool()
            .ok_or_else(|| {
                format!(
                    "{} ({}): `requires_confirm` must be a boolean",
                    what, name
                )
            })?;
        let aliases_v = req_field(item, "aliases", &what)?;
        let aliases_arr = aliases_v
            .as_array()
            .ok_or_else(|| format!("{} ({}): `aliases` must be an array", what, name))?;
        let mut aliases = Vec::with_capacity(aliases_arr.len());
        for (j, al) in aliases_arr.iter().enumerate() {
            let a = al.as_str().ok_or_else(|| {
                format!(
                    "{} ({}): aliases[{}] must be a string",
                    what, name, j
                )
            })?;
            if a.trim().is_empty() {
                return Err(format!("{} ({}): aliases[{}] is empty", what, name, j));
            }
            aliases.push(a.to_string());
        }
        out.push(CatalogEntry {
            name,
            version,
            summary,
            description,
            args,
            mutates,
            undoable,
            requires_confirm,
            aliases,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Minimal SCMB v1 plan fixture encoder (schema 9 lines; schema-8 migration)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct FixtureLayer {
    pub name: String,
    pub color: String,
    pub lineweight_mm: f64,
    pub linetype: String,
    pub visible: bool,
    pub locked: bool,
}

#[derive(Debug, Clone)]
pub struct FixtureLine {
    pub id: String,
    pub layer: String,
    pub confirmed: bool,
    pub declared: bool,
    pub a_um: (i64, i64),
    pub b_um: (i64, i64),
}

impl FixtureLayer {
    pub fn new(name: &str, locked: bool) -> FixtureLayer {
        FixtureLayer {
            name: name.to_string(),
            color: "#1B222A".to_string(),
            lineweight_mm: 0.25,
            linetype: "continuous".to_string(),
            visible: true,
            locked,
        }
    }
}

struct Enc {
    out: Vec<u8>,
    strings: Vec<String>,
    index: std::collections::BTreeMap<String, u64>,
}

impl Enc {
    fn new() -> Enc {
        let mut index = std::collections::BTreeMap::new();
        index.insert(String::new(), 0u64);
        Enc {
            out: Vec::new(),
            strings: vec![String::new()],
            index,
        }
    }

    fn put_u8(&mut self, v: u8) {
        self.out.push(v);
    }

    fn put_flag(&mut self, v: bool) {
        self.out.push(if v { 1 } else { 0 });
    }

    fn put_u64(&mut self, mut v: u64) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                self.out.push(byte);
                break;
            }
            self.out.push(byte | 0x80);
        }
    }

    fn put_i64(&mut self, v: i64) {
        let zz = ((v as u64).wrapping_shl(1)) ^ ((v >> 63) as u64);
        self.put_u64(zz);
    }

    fn put_f64(&mut self, v: f64) {
        assert!(v.is_finite(), "fixture f64 must be finite");
        let normalized = if v == 0.0 { 0.0 } else { v };
        self.out.extend_from_slice(&normalized.to_bits().to_le_bytes());
    }

    fn intern(&mut self, s: &str) -> u64 {
        if let Some(found) = self.index.get(s) {
            return *found;
        }
        let next = self.strings.len() as u64;
        self.strings.push(s.to_string());
        self.index.insert(s.to_string(), next);
        next
    }

    fn put_str(&mut self, s: &str) {
        let idx = self.intern(s);
        self.put_u64(idx);
    }
}

fn build_string_table(strings: &[String]) -> Vec<u8> {
    let count = strings.len() as u32;
    let mut st = Vec::new();
    st.extend_from_slice(&count.to_le_bytes());
    let mut at: u32 = 0;
    for s in strings {
        st.extend_from_slice(&at.to_le_bytes());
        at += s.len() as u32;
    }
    st.extend_from_slice(&at.to_le_bytes());
    for s in strings {
        st.extend_from_slice(s.as_bytes());
    }
    st
}

fn assemble_scmb(schema: u16, e: Enc, ends: &[usize]) -> Vec<u8> {
    let strings = e.strings;
    let body = e.out;
    let string_table = build_string_table(&strings);
    let section_count = 1usize + ends.len();
    let table_bytes = section_count * 12usize;
    let header_bytes = 32usize;
    let first_payload = header_bytes + table_bytes;
    let sections_length = table_bytes + string_table.len() + body.len();
    let file_length = header_bytes + sections_length;

    let mut table = Vec::with_capacity(table_bytes);
    table.extend_from_slice(&1u16.to_le_bytes());
    table.extend_from_slice(&0u16.to_le_bytes());
    table.extend_from_slice(&(first_payload as u32).to_le_bytes());
    table.extend_from_slice(&(string_table.len() as u32).to_le_bytes());
    let body_start = first_payload + string_table.len();
    let mut prev_end = 0usize;
    for (i, end) in ends.iter().enumerate() {
        table.extend_from_slice(&((i as u16) + 2).to_le_bytes());
        table.extend_from_slice(&0u16.to_le_bytes());
        table.extend_from_slice(&((body_start + prev_end) as u32).to_le_bytes());
        table.extend_from_slice(&((end - prev_end) as u32).to_le_bytes());
        prev_end = *end;
    }
    let mut payload = Vec::with_capacity(sections_length);
    payload.extend_from_slice(&table);
    payload.extend_from_slice(&string_table);
    payload.extend_from_slice(&body);
    let checksum = crc32c(&payload);

    let mut file = Vec::with_capacity(file_length);
    file.extend_from_slice(b"SCMB");
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&schema.to_le_bytes());
    file.extend_from_slice(&0u16.to_le_bytes());
    file.extend_from_slice(&(header_bytes as u16).to_le_bytes());
    file.extend_from_slice(&(sections_length as u32).to_le_bytes());
    file.extend_from_slice(&checksum.to_le_bytes());
    file.extend_from_slice(&(section_count as u32).to_le_bytes());
    file.extend_from_slice(&(file_length as u64).to_le_bytes());
    file.extend_from_slice(&payload);
    file
}

fn put_common_entity(
    e: &mut Enc,
    id: &str,
    kind_tag: u8,
    layer: &str,
    confirmed: bool,
    declared: bool,
    sensed_id: &str,
    residual_um: f64,
    confidence: f64,
) {
    e.put_str(id);
    e.put_u8(kind_tag);
    e.put_str(layer);
    e.put_u8(if confirmed { 1 } else { 0 });
    e.put_u8(if declared { 0 } else { 1 });
    e.put_str(sensed_id);
    e.put_f64(residual_um);
    e.put_f64(confidence);
}

/// Encode a minimal canonical SCMB v1 schema-10 plan containing line entities
/// in model space and a default `layout1`/`vp1` full-page 1:1 sheet. Used to
/// build deterministic fixtures the CLI cannot author (a layer with
/// `locked: true`).
pub fn encode_scmb_plan_fixture(
    name: &str,
    paper_width_um: i64,
    paper_height_um: i64,
    layers: &[FixtureLayer],
    lines: &[FixtureLine],
    next_id: i64,
) -> Vec<u8> {
    let mut e = Enc::new();
    let mut ends: Vec<usize> = Vec::new();
    // section 2: schema_version
    e.put_u64(10);
    ends.push(e.out.len());
    // section 3: name
    e.put_str(name);
    ends.push(e.out.len());
    // section 4: paper
    e.put_i64(paper_width_um);
    e.put_i64(paper_height_um);
    ends.push(e.out.len());
    // section 5: layers
    e.put_u64(layers.len() as u64);
    for layer in layers {
        e.put_str(&layer.name);
        e.put_str(&layer.color);
        e.put_f64(layer.lineweight_mm);
        e.put_str(&layer.linetype);
        e.put_flag(layer.visible);
        e.put_flag(layer.locked);
    }
    ends.push(e.out.len());
    // section 6: entities (lines only)
    e.put_u64(lines.len() as u64);
    for line in lines {
        put_common_entity(
            &mut e,
            &line.id,
            0, // line
            &line.layer,
            line.confirmed,
            line.declared,
            "",
            0.0,
            1.0,
        );
        e.put_i64(line.a_um.0);
        e.put_i64(line.a_um.1);
        e.put_i64(line.b_um.0);
        e.put_i64(line.b_um.1);
    }
    ends.push(e.out.len());
    // section 7: next_id
    e.put_u64(next_id as u64);
    ends.push(e.out.len());
    // section 8: sheets (one default layout1 with vp1 full-page 1:1)
    e.put_u64(1);
    e.put_str("layout1");
    e.put_str("Layout1");
    e.put_i64(paper_width_um);
    e.put_i64(paper_height_um);
    e.put_u64(0); // sheet paper entities: none
    e.put_u64(1); // viewports
    e.put_str("vp1");
    e.put_i64(paper_width_um / 2);
    e.put_i64(paper_height_um / 2);
    e.put_i64(paper_width_um);
    e.put_i64(paper_height_um);
    e.put_i64(paper_width_um / 2);
    e.put_i64(paper_height_um / 2);
    e.put_i64(1);
    e.put_i64(0);
    e.put_flag(false);
    ends.push(e.out.len());
    assemble_scmb(10, e, &ends)
}

/// Genuine schema-8 SCMB plan used by the schema-8 read/migration check if
/// the Blood teammate's committed `loop/tests/fixtures/plan-schema8.scarpa`
/// fixture is not present: line + polyline (no bulges) + text (schema-8 tag
/// 4), all confirmed declared on layer `0`, next_id 4.
pub fn schema8_migration_fixture_plan() -> Vec<u8> {
    let mut e = Enc::new();
    let mut ends: Vec<usize> = Vec::new();
    // section 2: schema_version (schema 8)
    e.put_u64(8);
    ends.push(e.out.len());
    // section 3: name
    e.put_str("schema8-fixture");
    ends.push(e.out.len());
    // section 4: paper
    e.put_i64(420_000);
    e.put_i64(297_000);
    ends.push(e.out.len());
    // section 5: one default layer `0`
    e.put_u64(1);
    e.put_str("0");
    e.put_str("#1B222A");
    e.put_f64(0.25);
    e.put_str("continuous");
    e.put_flag(true);
    e.put_flag(false);
    ends.push(e.out.len());
    // section 6: 3 entities (line tag 0, polyline tag 1, text tag 4 in v8)
    e.put_u64(3);
    put_common_entity(&mut e, "e1", 0, "0", true, true, "", 0.0, 1.0);
    e.put_i64(10_000);
    e.put_i64(10_000);
    e.put_i64(60_000);
    e.put_i64(10_000);
    put_common_entity(&mut e, "e2", 1, "0", true, true, "", 0.0, 1.0);
    e.put_u64(4);
    for (x, y) in [
        (100_000, 10_000),
        (160_000, 10_000),
        (160_000, 40_000),
        (100_000, 40_000),
    ] {
        e.put_i64(x);
        e.put_i64(y);
    }
    e.put_flag(true);
    put_common_entity(&mut e, "e3", 4, "0", true, true, "", 0.0, 1.0);
    e.put_i64(20_000);
    e.put_i64(60_000);
    e.put_i64(3500);
    e.put_i64(0);
    e.put_str("KITCHEN");
    ends.push(e.out.len());
    // section 7: next_id
    e.put_u64(4);
    ends.push(e.out.len());
    assemble_scmb(8, e, &ends)
}

/// Fixture: plan with unlocked layer `0` and locked layer `locked`; e1 is a
/// confirmed line on `locked`, e2 a proposed line on `0`, e3 a proposed line
/// on `locked`; next_id = 4.
pub fn locked_layer_fixture_plan() -> Vec<u8> {
    let layers = vec![FixtureLayer::new("0", false), FixtureLayer::new("locked", true)];
    let lines = vec![
        FixtureLine {
            id: "e1".to_string(),
            layer: "locked".to_string(),
            confirmed: true,
            declared: true,
            a_um: (10_000, 10_000),
            b_um: (50_000, 10_000),
        },
        FixtureLine {
            id: "e2".to_string(),
            layer: "0".to_string(),
            confirmed: false,
            declared: true,
            a_um: (10_000, 30_000),
            b_um: (50_000, 30_000),
        },
        FixtureLine {
            id: "e3".to_string(),
            layer: "locked".to_string(),
            confirmed: false,
            declared: true,
            a_um: (10_000, 50_000),
            b_um: (50_000, 50_000),
        },
    ];
    encode_scmb_plan_fixture(
        "locked-fixture",
        420_000,
        297_000,
        &layers,
        &lines,
        4,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Multi-block message (> 64 bytes) exercises padding/length handling.
        let long = vec![b'a'; 1000];
        assert_eq!(
            sha256_hex(&long),
            "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"
        );
        assert!(is_sha256_hex(&sha256_hex(b"x")));
        assert!(!is_sha256_hex(&"A".repeat(64)));
        assert!(!is_sha256_hex(&"g".repeat(64)));
        assert!(!is_sha256_hex("abc"));
    }

    #[test]
    fn crc32c_known_vector() {
        assert_eq!(crc32c(b"123456789"), 0xE306_9283);
        assert_eq!(crc32c(b""), 0);
        assert_eq!(crc32c(b"123456789").to_le_bytes(), [0x83, 0x92, 0x06, 0xE3]);
    }

    fn sample_actor() -> Value {
        serde_json::json!({"kind": "human", "id": "architect"})
    }

    fn sample_result_json() -> Value {
        serde_json::json!({
            "schema": "scarpa.command.result/1",
            "ok": true,
            "name": "drawing.line.create",
            "version": 1,
            "actor": sample_actor(),
            "mode": "preview",
            "result": {"entity_id": "e7"},
            "change": {
                "command": "drawing.line.create",
                "args": {"layer": "walls", "a_um": [0, 0], "b_um": [5000, 0]},
                "actor": sample_actor(),
                "mode": "preview",
                "affected_ids": ["e7"],
                "before_sha256": "a".repeat(64),
                "after_sha256": "b".repeat(64)
            },
            "register": "FACTS 0 / DERIVED 12 / ESTIMATES 0 / PROPOSED 0 / not claimed: semantic labels, material properties, code compliance"
        })
    }

    #[test]
    fn parses_valid_command_result() {
        let text = serde_json::to_string(&sample_result_json()).unwrap();
        let doc = parse_command_result(&text).unwrap();
        assert_eq!(doc.name, "drawing.line.create");
        assert_eq!(doc.version, 1);
        assert_eq!(doc.actor, Actor { kind: "human".into(), id: "architect".into() });
        assert_eq!(doc.mode, "preview");
        assert_eq!(doc.result["entity_id"], "e7");
        assert_eq!(doc.change.affected_ids, vec!["e7"]);
        assert_eq!(doc.change.before_sha256, "a".repeat(64));
        assert_eq!(doc.change.after_sha256, "b".repeat(64));
        validate_result_register(&doc.register, 0).unwrap();
    }

    #[test]
    fn rejects_malformed_command_results() {
        let good = sample_result_json();
        assert!(parse_command_result("not json").unwrap_err().contains("not parseable"));
        let mut v = good.clone();
        v["schema"] = serde_json::json!("scarpa.command.result/2");
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("schema expected"));
        let mut v = good.clone();
        v["ok"] = serde_json::json!(false);
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("ok"));
        let mut v = good.clone();
        v["actor"]["kind"] = serde_json::json!("robot");
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("actor.kind"));
        let mut v = good.clone();
        v["mode"] = serde_json::json!("apply");
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("mode"));
        let mut v = good.clone();
        v["result"] = serde_json::json!([]);
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("result"));
        let mut v = good.clone();
        v["change"]["affected_ids"] = serde_json::json!([7]);
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("affected_ids"));
        let mut v = good.clone();
        v["change"]["before_sha256"] = serde_json::json!("xyz");
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("before_sha256"));
        let mut v = good.clone();
        v["change"]["args"] = serde_json::json!([]);
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("args"));
        let mut v = good.clone();
        v["register"] = serde_json::json!("");
        assert!(parse_command_result(&v.to_string())
            .unwrap_err()
            .contains("register"));
    }

    #[test]
    fn validates_result_register_honesty() {
        let reg = "FACTS 0 / DERIVED 12 / ESTIMATES 0 / PROPOSED 1 / not claimed: semantic labels, material properties";
        validate_result_register(reg, 1).unwrap();
        assert!(validate_result_register(reg, 0)
            .unwrap_err()
            .contains("PROPOSED"));
        let facts = reg.replace("FACTS 0", "FACTS 2");
        assert!(validate_result_register(&facts, 1)
            .unwrap_err()
            .contains("FACTS"));
        let est = reg.replace("ESTIMATES 0", "ESTIMATES 3");
        assert!(validate_result_register(&est, 1)
            .unwrap_err()
            .contains("ESTIMATES"));
        let empty_nc = reg.replace(
            "not claimed: semantic labels, material properties",
            "not claimed:",
        );
        assert!(validate_result_register(&empty_nc, 1)
            .unwrap_err()
            .contains("not claimed"));
        assert!(validate_result_register("DERIVED 1", 0)
            .unwrap_err()
            .contains("FACTS"));
    }

    #[test]
    fn result_without_actor_masks_only_actor_fields() {
        let text = serde_json::to_string(&sample_result_json()).unwrap();
        let doc = parse_command_result(&text).unwrap();
        let masked = result_without_actor(&doc).unwrap();
        assert!(masked.get("actor").is_none());
        assert!(masked["change"].get("actor").is_none());
        assert_eq!(masked["name"], "drawing.line.create");
        let mut other = sample_result_json();
        other["actor"] = serde_json::json!({"kind": "agent", "id": "agent-1"});
        other["change"]["actor"] = serde_json::json!({"kind": "agent", "id": "agent-1"});
        let doc2 = parse_command_result(&other.to_string()).unwrap();
        assert_eq!(masked, result_without_actor(&doc2).unwrap());
        // A real difference outside actor still shows up.
        let mut diff = other.clone();
        diff["result"]["entity_id"] = serde_json::json!("e8");
        let doc3 = parse_command_result(&diff.to_string()).unwrap();
        assert_ne!(masked, result_without_actor(&doc3).unwrap());
    }

    fn catalog_entry(name: &str, args: Value) -> Value {
        serde_json::json!({
            "name": name,
            "version": 1,
            "summary": format!("{} summary", name),
            "description": format!("{} description", name),
            "args": args,
            "mutates": "document",
            "undoable": false,
            "requires_confirm": false,
            "aliases": ["x"]
        })
    }

    fn catalog_for_new_commands() -> String {
        let items: Vec<Value> = NEW_COMMANDS
            .iter()
            .map(|name| {
                let spec = EXPECTED_NEW_ARGS
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, a)| *a)
                    .unwrap();
                let args: Vec<Value> = spec
                    .iter()
                    .map(|(n, req)| serde_json::json!({"name": n, "type": "token", "required": req}))
                    .collect();
                catalog_entry(name, Value::Array(args))
            })
            .collect();
        Value::Array(items).to_string()
    }

    #[test]
    fn parses_command_catalog_with_typed_args() {
        let text = catalog_for_new_commands();
        let entries = parse_command_catalog_full(&text).unwrap();
        assert_eq!(entries.len(), NEW_COMMANDS.len());
        for name in NEW_COMMANDS {
            let entry = entries.iter().find(|e| e.name == name).unwrap();
            assert_eq!(entry.version, 1);
            let spec = EXPECTED_NEW_ARGS
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, a)| *a)
                .unwrap();
            for (an, req) in spec {
                let arg = entry.args.iter().find(|a| a.name == *an).unwrap();
                assert_eq!(arg.required, *req);
                assert!(!arg.ty.is_empty());
            }
        }
    }

    #[test]
    fn rejects_malformed_catalogs() {
        assert!(parse_command_catalog_full("not json")
            .unwrap_err()
            .contains("not valid JSON"));
        assert!(parse_command_catalog_full("{}")
            .unwrap_err()
            .contains("commands"));
        assert!(parse_command_catalog_full("[]")
            .unwrap_err()
            .contains("empty"));
        let dup = Value::Array(vec![
            catalog_entry("layer.create", serde_json::json!([])),
            catalog_entry("layer.create", serde_json::json!([])),
        ]);
        assert!(parse_command_catalog_full(&dup.to_string())
            .unwrap_err()
            .contains("duplicate"));
        // Missing args field.
        let mut entry = catalog_entry("layer.create", serde_json::json!([]));
        entry.as_object_mut().unwrap().remove("args");
        assert!(parse_command_catalog_full(&Value::Array(vec![entry]).to_string())
            .unwrap_err()
            .contains("args"));
        // Arg entry must be a typed object with boolean required.
        let bad_arg = catalog_entry(
            "layer.create",
            serde_json::json!([{"name": "name", "type": "token"}]),
        );
        assert!(
            parse_command_catalog_full(&Value::Array(vec![bad_arg]).to_string())
                .unwrap_err()
                .contains("required")
        );
        let empty_type = catalog_entry(
            "layer.create",
            serde_json::json!([{"name": "name", "type": "", "required": true}]),
        );
        assert!(
            parse_command_catalog_full(&Value::Array(vec![empty_type]).to_string())
                .unwrap_err()
                .contains("type")
        );
        // undoable true is refused for schema 8.
        let mut undoable = catalog_entry("layer.create", serde_json::json!([]));
        undoable["undoable"] = serde_json::json!(true);
        assert!(
            parse_command_catalog_full(&Value::Array(vec![undoable]).to_string())
                .unwrap_err()
                .contains("undoable")
        );
        // Bad mutates enum, non-bool requires_confirm, non-string alias.
        let mut bad_mut = catalog_entry("layer.create", serde_json::json!([]));
        bad_mut["mutates"] = serde_json::json!("maybe");
        assert!(parse_command_catalog_full(&Value::Array(vec![bad_mut]).to_string())
            .unwrap_err()
            .contains("mutates"));
        let mut bad_confirm = catalog_entry("layer.create", serde_json::json!([]));
        bad_confirm["requires_confirm"] = serde_json::json!("yes");
        assert!(
            parse_command_catalog_full(&Value::Array(vec![bad_confirm]).to_string())
                .unwrap_err()
                .contains("requires_confirm")
        );
        let mut bad_alias = catalog_entry("layer.create", serde_json::json!([]));
        bad_alias["aliases"] = serde_json::json!([1]);
        assert!(parse_command_catalog_full(&Value::Array(vec![bad_alias]).to_string())
            .unwrap_err()
            .contains("aliases"));
    }

    #[test]
    fn catalog_wrapper_forms_are_accepted() {
        let arr: Value = serde_json::from_str(&catalog_for_new_commands()).unwrap();
        let wrapped = serde_json::json!({"commands": arr});
        assert_eq!(
            parse_command_catalog_full(&wrapped.to_string()).unwrap().len(),
            NEW_COMMANDS.len()
        );
        let wrapped2 = serde_json::json!({"catalog": arr});
        assert_eq!(
            parse_command_catalog_full(&wrapped2.to_string()).unwrap().len(),
            NEW_COMMANDS.len()
        );
    }

    #[test]
    fn envelope_builder_shape() {
        let env = make_envelope(
            "drawing.line.create",
            1,
            "agent",
            "agent-1",
            "commit",
            serde_json::json!({"layer": "walls"}),
        );
        assert_eq!(env["schema"], "scarpa.command/1");
        assert_eq!(env["actor"]["kind"], "agent");
        assert_eq!(env["actor"]["id"], "agent-1");
        assert_eq!(env["mode"], "commit");
        assert_eq!(env["version"], 1);
        assert_eq!(env["args"]["layer"], "walls");
    }

    #[test]
    fn scmb_fixture_has_valid_header_crc_and_is_deterministic() {
        let bytes = locked_layer_fixture_plan();
        assert_eq!(&bytes[..4], b"SCMB");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), 1);
        assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 10);
        assert_eq!(u16::from_le_bytes([bytes[8], bytes[9]]), 0);
        assert_eq!(u16::from_le_bytes([bytes[10], bytes[11]]), 32);
        let payload_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
        let checksum = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        assert_eq!(u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]), 8);
        let file_len = u64::from_le_bytes([
            bytes[24], bytes[25], bytes[26], bytes[27], bytes[28], bytes[29], bytes[30], bytes[31],
        ]) as usize;
        assert_eq!(file_len, bytes.len());
        assert_eq!(payload_len, bytes.len() - 32);
        assert_eq!(checksum, crc32c(&bytes[32..]));
        // Section table is contiguous starting at 128 (8 sections × 12 bytes).
        let mut expected_offset = 32u32 + 8 * 12;
        for i in 0..8usize {
            let at = 32 + i * 12;
            let id = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as u32;
            assert_eq!(id, i as u32 + 1);
            let flags = u16::from_le_bytes([bytes[at + 2], bytes[at + 3]]);
            assert_eq!(flags, 0);
            let offset = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
            let length = u32::from_le_bytes([bytes[at + 8], bytes[at + 9], bytes[at + 10], bytes[at + 11]]);
            assert_eq!(offset, expected_offset);
            assert!(length >= 1);
            expected_offset += length;
        }
        assert_eq!(expected_offset as usize, bytes.len());
        assert_eq!(bytes, locked_layer_fixture_plan());
    }
}
