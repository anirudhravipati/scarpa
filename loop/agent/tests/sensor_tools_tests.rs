//! Sensor tools: subprocess bridge to scarpa-sense / scarpa-trace, workspace path confinement
//! (lexical, canonical and symlink-free checks), tool-surface filtering and auditing.

mod common;

use common::*;
use scarpa_agent::error::codes;
use scarpa_agent::sensor::{
    confined_input, confined_output, confined_output_dir, discover_sensor_exe, execute_sensor,
    is_link_like,
};
use scarpa_agent::tools::build_tool_surface;
use serde_json::json;
use std::fs;

const MINIMAL_DXF: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nWALLS\n10\n0\n20\n0\n11\n100\n21\n0\n0\nENDSEC\n0\nEOF\n";

fn sensor_spec(sensors: &[&str]) -> scarpa_agent::spec::AgentSpec {
    let mut v = base_spec("senser");
    v["tools"]["sensors"] = json!(sensors);
    spec_from_value(&v)
}

#[test]
fn sensor_tool_surface_is_filtered_by_spec() {
    let cat = catalog();
    let spec = sensor_spec(&["dxf", "trace"]);
    let tools = build_tool_surface(&spec, &cat).unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert!(names.contains(&"sensor_dxf"));
    assert!(names.contains(&"sensor_trace"));
    assert!(!names.contains(&"sensor_image"));
    let trace = tools.iter().find(|t| t.name == "sensor_trace").unwrap();
    assert_eq!(trace.parameters["required"], json!(["op", "spec"]));
    let dxf = tools.iter().find(|t| t.name == "sensor_dxf").unwrap();
    assert_eq!(dxf.parameters["required"], json!(["input"]));
    assert_eq!(dxf.parameters["additionalProperties"], false);
}

#[test]
fn paths_are_confined_to_the_workspace() {
    let ws = temp_ws();
    let outside_dir = tempfile::tempdir().unwrap();
    let outside_file = outside_dir.path().join("outside.dxf");
    fs::write(&outside_file, MINIMAL_DXF).unwrap();
    fs::write(ws.ws.join("in.dxf"), MINIMAL_DXF).unwrap();
    fs::create_dir_all(ws.ws.join("sub")).unwrap();
    fs::write(ws.ws.join("sub").join("also.dxf"), MINIMAL_DXF).unwrap();

    // Inputs inside the workspace: relative, ./-normalised and absolute.
    assert_eq!(confined_input(&ws.ws, "in.dxf").unwrap(), ws.ws.join("in.dxf"));
    assert_eq!(confined_input(&ws.ws, "./sub/../in.dxf").unwrap(), ws.ws.join("in.dxf"));
    assert_eq!(confined_input(&ws.ws, "sub/also.dxf").unwrap(), ws.ws.join("sub").join("also.dxf"));
    assert_eq!(
        confined_input(&ws.ws, &ws.ws.join("in.dxf").display().to_string()).unwrap(),
        ws.ws.join("in.dxf")
    );

    // Inputs escaping the workspace are refused as PathOutsideWorkspace.
    let outside_str = outside_file.display().to_string();
    for bad in ["../outside.dxf", "sub/../../outside.dxf", &outside_str] {
        let err = confined_input(&ws.ws, bad).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "input {bad}: {err}");
    }
    // A `..` escape is refused even when the target does not exist.
    let err = confined_input(&ws.ws, "../nope.dxf").unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);
    // Missing inside path is a typed IO error, not a traversal.
    let err = confined_input(&ws.ws, "nope.dxf").unwrap_err();
    assert_eq!(err.code, codes::IO);
    // Empty path refused.
    assert_eq!(confined_input(&ws.ws, "").unwrap_err().code, codes::PATH_OUTSIDE_WORKSPACE);

    // Outputs: nested inside directories are created; escapes are refused and create nothing.
    let out = confined_output(&ws.ws, "out/deep/result.json").unwrap();
    assert!(out.starts_with(&ws.ws));
    assert!(ws.ws.join("out").join("deep").is_dir());
    assert_eq!(confined_output(&ws.ws, "top.json").unwrap(), ws.ws.join("top.json"));
    let before: Vec<_> = fs::read_dir(outside_dir.path()).unwrap().collect();
    let outside_out = outside_dir.path().join("escaped.json").display().to_string();
    let mut bad_outputs: Vec<&str> = vec!["../escaped.json", "out/../../escaped.json"];
    // A backslash is a path separator only on Windows; on Unix it is an ordinary file name.
    #[cfg(windows)]
    bad_outputs.push("..\\escaped.json");
    bad_outputs.push(&outside_out);
    for bad in bad_outputs {
        let err = confined_output(&ws.ws, bad).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "output {bad}: {err}");
    }
    let after: Vec<_> = fs::read_dir(outside_dir.path()).unwrap().collect();
    assert_eq!(before.len(), after.len(), "no file may be created outside the workspace");
    assert!(!outside_dir.path().join("escaped.json").exists());
}

#[test]
fn sensor_dxf_runs_the_real_sense_binary_and_summarizes_output() {
    let ws = temp_ws();
    let spec = sensor_spec(&["dxf"]);
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-sensor");
    fs::write(ws.ws.join("wall.dxf"), MINIMAL_DXF).unwrap();

    if sense_exe().is_none() {
        let err = execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf"})).unwrap_err();
        assert_eq!(err.code, codes::SENSOR_UNAVAILABLE);
        return;
    }

    // Default output lands under the workspace's agent work directory.
    let content = execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf"})).unwrap();
    assert_eq!(content["ok"], true);
    assert_eq!(content["sensor"], "dxf");
    let out_rel = content["output"].as_str().unwrap();
    assert!(out_rel.starts_with(".scarpa-agent/work/"), "{out_rel}");
    assert!(out_rel.ends_with(".sensed.json"));
    assert!(ws.ws.join(out_rel).is_file());
    assert_eq!(content["summary"]["schema"], "scarpa.sensed/1");
    assert_eq!(content["summary"]["entity_count"], 1);
    assert_eq!(content["summary"]["by_kind"]["line"], 1);
    assert_eq!(content["summary"]["paper"]["width_um"], 420000);
    assert_eq!(content["summary"]["source"]["name"], "wall.dxf");
    let sensed = read_json(&ws.ws.join(out_rel));
    assert_eq!(sensed["schema"], "scarpa.sensed/1");
    assert_eq!(sensed["entities"].as_array().unwrap().len(), 1);

    // Explicit workspace-relative output and options.
    let content = execute_sensor(
        &ctx,
        "dxf",
        &json!({"input": "wall.dxf", "output": "sensed/wall.json", "paper": "297x210", "units": "mm"}),
    )
    .unwrap();
    assert_eq!(content["output"], "sensed/wall.json");
    let sensed = read_json(&ws.ws.join("sensed").join("wall.json"));
    assert_eq!(sensed["paper"]["width_um"], 297000);

    // Typed argument errors.
    assert_eq!(execute_sensor(&ctx, "dxf", &json!({})).unwrap_err().code, codes::INVALID_ARGS);
    assert_eq!(
        execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf", "units": "furlong"})).unwrap_err().code,
        codes::INVALID_ARGS
    );
    assert_eq!(
        execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf", "extra": 1})).unwrap_err().code,
        codes::INVALID_ARGS
    );
    assert_eq!(execute_sensor(&ctx, "dxf", &json!("not-an-object")).unwrap_err().code, codes::INVALID_ARGS);

    // Path refusals happen before the sensor runs and leave nothing behind.
    let err = execute_sensor(&ctx, "dxf", &json!({"input": "../outside.dxf"})).unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);
    let err = execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf", "output": "../escape.json"})).unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);
    assert!(!ws.ws.parent().unwrap().join("escape.json").exists());

    // Tool execution through the surface audits the sensor call.
    let tools = build_tool_surface(&spec, &catalog()).unwrap();
    let tool = tools.iter().find(|t| t.name == "sensor_dxf").unwrap();
    let outcome = ctx.execute_tool(tool, &json!({"input": "wall.dxf", "output": "audited.json"}));
    assert!(outcome.ok, "{:?}", outcome.error);
    assert_eq!(outcome.content["ok"], true);
    let records = audit_records(&audit_path(&ws.ws));
    let rec = records
        .iter()
        .find(|r| r["event"] == "tool_call" && r["tool"] == "sensor_dxf")
        .expect("sensor audit record");
    assert_eq!(rec["actor"], "agent:senser");
    assert_eq!(rec["ok"], true);
    assert_eq!(rec["args"]["input"], "wall.dxf");
}

#[test]
fn sensor_trace_is_confined_and_reports_typed_errors() {
    let ws = temp_ws();
    let spec = sensor_spec(&["trace"]);
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-trace");

    // Argument validation and confinement happen before any binary is needed.
    assert_eq!(
        execute_sensor(&ctx, "trace", &json!({"op": "bogus", "spec": "trace.json"})).unwrap_err().code,
        codes::INVALID_ARGS
    );
    assert_eq!(
        execute_sensor(&ctx, "trace", &json!({"op": "fit"})).unwrap_err().code,
        codes::INVALID_ARGS
    );
    let err = execute_sensor(&ctx, "trace", &json!({"op": "fit", "spec": "../outside.json"})).unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);
    fs::write(ws.ws.join("trace.json"), "{}").unwrap();
    let err = execute_sensor(&ctx, "trace", &json!({"op": "fit", "spec": "trace.json", "out": "../esc"})).unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);

    match discover_sensor_exe("trace", &ctx.loop_cli) {
        None => {
            let err = execute_sensor(&ctx, "trace", &json!({"op": "fit", "spec": "trace.json"})).unwrap_err();
            assert_eq!(err.code, codes::SENSOR_UNAVAILABLE);
            assert!(err.message.contains("scarpa-trace"));
        }
        Some(_) => {
            // An empty spec object is refused typed by scarpa-trace; no result.json is produced.
            let err = execute_sensor(&ctx, "trace", &json!({"op": "fit", "spec": "trace.json"})).unwrap_err();
            assert!(
                matches!(err.code.as_str(), codes::SENSOR_FAILED | codes::INVALID_ARGS),
                "{err}"
            );
            assert!(!ws.ws.join("esc").exists());
        }
    }
}

#[test]
fn sensor_image_validates_args_and_confines_paths() {
    let ws = temp_ws();
    let spec = sensor_spec(&["image"]);
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-image");
    assert_eq!(execute_sensor(&ctx, "image", &json!({})).unwrap_err().code, codes::INVALID_ARGS);
    assert_eq!(
        execute_sensor(&ctx, "image", &json!({"input": "x.png", "max_res": 10})).unwrap_err().code,
        codes::INVALID_ARGS
    );
    let err = execute_sensor(&ctx, "image", &json!({"input": "../outside.png"})).unwrap_err();
    assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE);
    fs::write(ws.ws.join("notpng.png"), "not a png").unwrap();
    let err = execute_sensor(&ctx, "image", &json!({"input": "notpng.png"})).unwrap_err();
    assert!(
        matches!(err.code.as_str(), codes::SENSOR_FAILED | codes::SENSOR_UNAVAILABLE),
        "{err}"
    );
}

fn make_junction(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if let Ok(s) = status {
            if s.success() {
                return std::fs::symlink_metadata(link).map(|md| is_link_like(&md)).unwrap_or(false);
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        // Unix equivalent of a junction: a directory symbolic link.
        std::os::unix::fs::symlink(target, link).is_ok()
            && std::fs::symlink_metadata(link)
                .map(|md| is_link_like(&md))
                .unwrap_or(false)
    }
}

fn make_file_symlink(link: &std::path::Path, target: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink"])
            .arg(link)
            .arg(target)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        if let Ok(s) = status {
            if s.success() {
                return std::fs::symlink_metadata(link).map(|md| is_link_like(&md)).unwrap_or(false);
            }
        }
        std::os::windows::fs::symlink_file(target, link).is_ok()
            && std::fs::symlink_metadata(link).map(|md| is_link_like(&md)).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
            && std::fs::symlink_metadata(link)
                .map(|md| is_link_like(&md))
                .unwrap_or(false)
    }
}

fn names(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
fn junctions_and_symlinks_are_refused_without_creating_anything_outside() {
    let ws = temp_ws();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.dxf"), MINIMAL_DXF).unwrap();
    fs::write(ws.ws.join("wall.dxf"), MINIMAL_DXF).unwrap();
    let spec = sensor_spec(&["dxf"]);
    let ctx = agent_ctx(&spec, &ws.ws, &ws.plan, "s-junction");

    let junction = ws.ws.join("junc");
    if make_junction(&junction, outside.path()) {
        assert!(is_link_like(&fs::symlink_metadata(&junction).unwrap()));
        let before = names(outside.path());

        // Output files and directories through the junction are refused before anything is
        // created: no directory is made inside the junction target.
        let err = confined_output(&ws.ws, "junc/out.json").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert!(err.message.contains("junction") || err.message.contains("symbolic link"), "{}", err.message);
        let err = confined_output(&ws.ws, "junc/newdir/deep/out.json").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        let err = confined_output_dir(&ws.ws, "junc/subdir").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert!(!outside.path().join("newdir").exists(), "must not create directories outside");
        assert!(!outside.path().join("subdir").exists(), "must not create directories outside");
        assert!(!outside.path().join("out.json").exists());

        // Inputs through the junction (existing file) are refused.
        let err = confined_input(&ws.ws, "junc/secret.dxf").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        let err = confined_input(&ws.ws, "junc").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");

        // The sensor tool refuses too and the outside file is never written.
        let err = execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf", "output": "junc/escape.json"})).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        let err = execute_sensor(&ctx, "dxf", &json!({"input": "junc/secret.dxf"})).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert_eq!(before, names(outside.path()), "nothing may be created outside the workspace");

        // A junction at `.scarpa-agent` must not let scratch/work directories escape either.
        let ws2 = temp_ws();
        let target2 = outside.path().join("work-outside");
        fs::create_dir_all(&target2).unwrap();
        let before2 = names(&target2);
        if make_junction(&ws2.ws.join(".scarpa-agent"), &target2) {
            let err = confined_output_dir(&ws2.ws, ".scarpa-agent/work").unwrap_err();
            assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
            assert_eq!(before2, names(&target2), "no work directory may be created outside");
        }
    } else {
        eprintln!("junctions unavailable on this host; junction checks skipped (documented in build report)");
    }

    // Pre-existing file symlink as the final output component.
    let target_file = outside.path().join("target.json");
    fs::write(&target_file, "ORIGINAL").unwrap();
    let out_link = ws.ws.join("outlink.json");
    if make_file_symlink(&out_link, &target_file) {
        let err = confined_output(&ws.ws, "outlink.json").unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert!(err.message.contains("symbolic link") || err.message.contains("junction"), "{}", err.message);
        let err = execute_sensor(&ctx, "dxf", &json!({"input": "wall.dxf", "output": "outlink.json"})).unwrap_err();
        assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        assert_eq!(fs::read_to_string(&target_file).unwrap(), "ORIGINAL", "symlink target untouched");

        // Pre-existing file symlink as an input component.
        let in_link = ws.ws.join("inlink.dxf");
        let outside_dxf = outside.path().join("outside.dxf");
        fs::write(&outside_dxf, MINIMAL_DXF).unwrap();
        if make_file_symlink(&in_link, &outside_dxf) {
            let err = confined_input(&ws.ws, "inlink.dxf").unwrap_err();
            assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
            let err = execute_sensor(&ctx, "dxf", &json!({"input": "inlink.dxf"})).unwrap_err();
            assert_eq!(err.code, codes::PATH_OUTSIDE_WORKSPACE, "{err}");
        }
    } else {
        eprintln!("file symlinks unavailable on this host; file-symlink checks skipped (documented in build report)");
    }
}
