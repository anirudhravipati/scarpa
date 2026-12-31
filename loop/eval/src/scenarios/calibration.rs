//! Scenario 5 — `calibration_and_sensor_edges`:
//! sensor determinism (two image runs byte-identical), honest calibration
//! (`image` without `--paper` is `unclaimed` with a non-empty note), A3 paper
//! at `--max-res 1600` recovering 6/6 truth lines, typed rejection of a corrupt
//! PNG (exit 1, no output), structured `commands --json` catalog (all 9
//! commands, deterministic), and `--help`/`help` exit 0 for both binaries.

use super::synthetic::{
    check_synthetic_sensed, ANGLE_TOL_DEG, ENDPOINT_TOL_UM, MAX_RESIDUAL_UM, MIN_PRECISION,
    MIN_RECALL, PAPER_H_UM, PAPER_W_UM,
};
use super::{ensure, require_file, ScenarioCtx, Tool};
use crate::model::{parse_sensed_file, validate_sensed_doc};
use crate::runner::{check_typed_failure, one_line_preview};
use serde_json::Value;

pub const A3_W_UM: f64 = 420_000.0;
pub const A3_H_UM: f64 = 297_000.0;

/// The nine v0 CLI commands the structured catalog must enumerate.
pub const EXPECTED_COMMANDS: [&str; 9] = [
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

/// Parse `scarpa-loop commands --json` and extract the ordered command names.
/// Accepts a top-level array of command objects (the v0 structured catalog) or
/// an object wrapping a `commands` (or `catalog`) array. Every entry must be
/// an object with a non-empty string `name`; duplicate names are rejected.
pub fn parse_command_catalog_names(text: &str) -> Result<Vec<String>, String> {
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
    let mut names: Vec<String> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| format!("commands --json: command[{}] is not an object", i))?;
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("commands --json: command[{}] lacks string `name`", i))?;
        if name.trim().is_empty() {
            return Err(format!("commands --json: command[{}] has empty `name`", i));
        }
        if names.iter().any(|n| n == name) {
            return Err(format!(
                "commands --json: duplicate command name `{}`",
                name
            ));
        }
        names.push(name.to_string());
    }
    Ok(names)
}

fn check_help_output(out: &crate::runner::CmdOutput, binary: &str, what: &str) -> Result<(), String> {
    ensure(
        out.ok(),
        format!(
            "`{} {}` should exit 0, got {}; stderr: {}; stdout: {}",
            binary,
            what,
            out.exit_description(),
            one_line_preview(&out.stderr),
            one_line_preview(&out.stdout)
        ),
    )?;
    ensure(
        !out.stdout.trim().is_empty(),
        format!("`{} {}` exited 0 but printed no help text", binary, what),
    )?;
    ensure(
        out.stdout.to_ascii_lowercase().contains(&binary.to_ascii_lowercase()),
        format!(
            "`{} {}` help output does not name the binary `{}`: {}",
            binary,
            what,
            binary,
            one_line_preview(&out.stdout)
        ),
    )?;
    Ok(())
}

pub fn run(ctx: &mut ScenarioCtx) {
    // 1. Synthetic fixtures: default A4 clean sheet + A3 sheet.
    ctx.run_step("sense.synthetic_fixtures", |ctx| {
        ctx.run_cli_ok(Tool::Sense, &["synthetic", "sheet.png", "truth.json"])?;
        require_file(ctx, "sheet.png")?;
        require_file(ctx, "truth.json")?;
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "synthetic",
                "a3.png",
                "a3.truth.json",
                "--paper",
                "420x297",
            ],
        )?;
        require_file(ctx, "a3.png")?;
        require_file(ctx, "a3.truth.json")?;
        Ok(())
    });

    // 2. Sensor determinism: two image runs on the same PNG are byte-identical.
    ctx.run_step("sense.image_deterministic", |ctx| {
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "image",
                "sheet.png",
                "--paper",
                "297x210",
                "--out",
                "sensed_a.json",
            ],
        )?;
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "image",
                "sheet.png",
                "--paper",
                "297x210",
                "--out",
                "sensed_b.json",
            ],
        )?;
        require_file(ctx, "sensed_a.json")?;
        require_file(ctx, "sensed_b.json")?;
        let a = ctx.read_bytes("sensed_a.json")?;
        let b = ctx.read_bytes("sensed_b.json")?;
        ensure(
            a == b,
            format!(
                "two image runs on the same PNG are not byte-identical: {} vs {} bytes",
                a.len(),
                b.len()
            ),
        )?;
        let sensed = parse_sensed_file(&ctx.path("sensed_a.json"))?;
        validate_sensed_doc(&sensed)?;
        ensure(
            sensed.calibration == "known",
            format!(
                "declared --paper image calibration is `{}`, expected `known`",
                sensed.calibration
            ),
        )?;
        ensure(
            (sensed.paper_width_um - PAPER_W_UM).abs() <= 1.0
                && (sensed.paper_height_um - PAPER_H_UM).abs() <= 1.0,
            format!(
                "declared A4 image paper is {}x{} µm",
                sensed.paper_width_um, sensed.paper_height_um
            ),
        )?;
        ctx.note(format!(
            "image determinism: two runs byte-identical ({} bytes), calibration=known, entities={}",
            a.len(),
            sensed.entities.len()
        ));
        Ok(())
    });

    // 3. Image without --paper: calibration is honestly `unclaimed` and the
    //    paper note explains the basis.
    ctx.run_step("sense.image_unclaimed", |ctx| {
        ctx.run_cli_ok(
            Tool::Sense,
            &["image", "sheet.png", "--out", "sensed_unclaimed.json"],
        )?;
        require_file(ctx, "sensed_unclaimed.json")?;
        let sensed = parse_sensed_file(&ctx.path("sensed_unclaimed.json"))?;
        validate_sensed_doc(&sensed)?;
        ensure(
            sensed.calibration == "unclaimed",
            format!(
                "image without --paper must set calibration=\"unclaimed\", got `{}` (note: {})",
                sensed.calibration, sensed.paper_note
            ),
        )?;
        ensure(
            !sensed.paper_note.trim().is_empty(),
            "image without --paper emitted calibration=unclaimed but an empty paper.note",
        )?;
        ensure(
            sensed.source_kind == "image",
            format!(
                "unclaimed image sensed source.kind is `{}`, expected `image`",
                sensed.source_kind
            ),
        )?;
        ctx.note(format!(
            "image unclaimed: calibration={} note={:?}",
            sensed.calibration, sensed.paper_note
        ));
        Ok(())
    });

    // 4. A3 paper at --max-res 1600 recovers all 6 truth lines within the
    //    tightened tolerances (endpoint <= 1500 µm, angle < 1.0°, recall and
    //    precision >= 0.90, residual <= 1000 µm).
    ctx.run_step("sense.image_a3_max_res", |ctx| {
        ctx.run_cli_ok(
            Tool::Sense,
            &[
                "image",
                "a3.png",
                "--paper",
                "420x297",
                "--max-res",
                "1600",
                "--out",
                "a3.sensed.json",
            ],
        )?;
        require_file(ctx, "a3.sensed.json")?;
        let summary = check_synthetic_sensed(
            ctx,
            "a3.sensed.json",
            "a3.truth.json",
            A3_W_UM,
            A3_H_UM,
            &format!(
                "A3 max-res 1600 (endpoint<={:.0} µm angle<{:.1}° recall/precision>={:.2} residual<={:.0} µm)",
                ENDPOINT_TOL_UM, ANGLE_TOL_DEG, MIN_RECALL, MAX_RESIDUAL_UM
            ),
        )?;
        ensure(
            summary.truth_lines == 6,
            format!(
                "A3 truth should contain 6 lines, got {}",
                summary.truth_lines
            ),
        )?;
        ensure(
            summary.matched == 6,
            format!(
                "A3 --max-res 1600 recovered {}/{} truth lines, expected 6/6 within tolerances (max_endpoint={:?} max_angle={:?} precision={:.3})",
                summary.matched, summary.truth_lines, summary.max_endpoint_um, summary.max_angle_deg, summary.precision
            ),
        )?;
        ensure(
            summary.recall >= MIN_RECALL && summary.precision >= MIN_PRECISION,
            format!(
                "A3 recall {:.3}/precision {:.3} below {:.2}",
                summary.recall, summary.precision, MIN_RECALL
            ),
        )?;
        ctx.note(format!(
            "A3 max-res 1600: recovered {}/{} truth lines from {} sensed lines (max_endpoint={:?} µm max_angle={:?}° max_residual={:.3} µm)",
            summary.matched, summary.truth_lines, summary.sensed_lines, summary.max_endpoint_um, summary.max_angle_deg, summary.max_residual_um
        ));
        Ok(())
    });

    // 5. Corrupt PNG: exit 1 typed `scarpa-sense for corrupt.png: <reason>`,
    //    no output file left behind.
    ctx.run_step("sense.image_corrupt_png", |ctx| {
        ctx.write_bytes(
            "corrupt.png",
            b"\x89PNG\r\n\x1a\ngarbage-not-a-valid-png-payload\x00\xff",
        )?;
        let out = ctx.run_cli(
            Tool::Sense,
            &["image", "corrupt.png", "--out", "corrupt.sensed.json"],
        )?;
        check_typed_failure(
            &out,
            "scarpa-sense",
            "corrupt.png",
            &ctx.path("corrupt.sensed.json"),
        )?;
        ctx.note(format!(
            "corrupt PNG: exit 1 typed, no output; stderr: {}",
            one_line_preview(&out.stderr)
        ));
        Ok(())
    });

    // 6. Structured `commands --json`: valid JSON with all 9 expected names,
    //    byte-identical on re-run.
    ctx.run_step("loop.commands_json", |ctx| {
        let first = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        let second = ctx.run_cli_ok(Tool::Loop, &["commands", "--json"])?;
        ensure(
            first.stdout == second.stdout,
            format!(
                "commands --json is not deterministic: {} bytes vs {} bytes",
                first.stdout.len(),
                second.stdout.len()
            ),
        )?;
        let names = parse_command_catalog_names(&first.stdout)?;
        for expected in EXPECTED_COMMANDS {
            ensure(
                names.iter().any(|n| n == expected),
                format!(
                    "commands --json catalog lacks `{}` (found: {})",
                    expected,
                    names.join(", ")
                ),
            )?;
        }
        ctx.note(format!(
            "commands --json: {} commands deterministic ({}), all 9 expected present",
            names.len(),
            names.join(", ")
        ));
        Ok(())
    });

    // 7. Help exits 0 for both CLIs: `scarpa-loop --help`, `scarpa-loop help`,
    //    `scarpa-sense --help`.
    ctx.run_step("cli.help", |ctx| {
        let out = ctx.run_cli_ok(Tool::Loop, &["--help"])?;
        check_help_output(&out, "scarpa-loop", "--help")?;
        let out = ctx.run_cli_ok(Tool::Loop, &["help"])?;
        check_help_output(&out, "scarpa-loop", "help")?;
        let out = ctx.run_cli_ok(Tool::Sense, &["--help"])?;
        check_help_output(&out, "scarpa-sense", "--help")?;
        ctx.note("help: scarpa-loop --help, scarpa-loop help, scarpa-sense --help all exit 0");
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog_array(names: &[&str]) -> String {
        let items: Vec<Value> = names
            .iter()
            .map(|n| {
                serde_json::json!({
                    "name": n,
                    "version": 1,
                    "summary": format!("{} summary", n),
                    "args": [],
                    "mutates": false,
                    "undoable": false,
                    "requires_confirm": false,
                    "aliases": []
                })
            })
            .collect();
        serde_json::to_string(&items).unwrap()
    }

    #[test]
    fn parses_command_catalog_array_and_wrapper() {
        let text = catalog_array(&EXPECTED_COMMANDS);
        let names = parse_command_catalog_names(&text).unwrap();
        assert_eq!(names, EXPECTED_COMMANDS.to_vec());
        for expected in EXPECTED_COMMANDS {
            assert!(names.iter().any(|n| n == expected));
        }
        let wrapped = serde_json::json!({
            "schema": "scarpa.commands/1",
            "commands": serde_json::from_str::<Value>(&text).unwrap()
        })
        .to_string();
        assert_eq!(
            parse_command_catalog_names(&wrapped).unwrap(),
            EXPECTED_COMMANDS.to_vec()
        );
        let catalog_wrapped = serde_json::json!({
            "catalog": serde_json::from_str::<Value>(&text).unwrap()
        })
        .to_string();
        assert_eq!(
            parse_command_catalog_names(&catalog_wrapped).unwrap(),
            EXPECTED_COMMANDS.to_vec()
        );
    }

    #[test]
    fn rejects_malformed_command_catalogs() {
        assert!(parse_command_catalog_names("not json")
            .unwrap_err()
            .contains("not valid JSON"));
        assert!(parse_command_catalog_names("{}")
            .unwrap_err()
            .contains("commands"));
        assert!(parse_command_catalog_names("[]")
            .unwrap_err()
            .contains("empty"));
        assert!(parse_command_catalog_names("[{\"name\": \"ok\"}, {\"version\": 1}]")
            .unwrap_err()
            .contains("lacks string `name`"));
        assert!(parse_command_catalog_names("[{\"name\": \" \"}]")
            .unwrap_err()
            .contains("empty `name`"));
        assert!(parse_command_catalog_names("[{\"name\": \"a\"}, {\"name\": \"a\"}]")
            .unwrap_err()
            .contains("duplicate"));
        assert!(parse_command_catalog_names("[42]")
            .unwrap_err()
            .contains("not an object"));
    }
}
