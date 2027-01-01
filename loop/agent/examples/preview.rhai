// Preview — read-only code-mode example: plan, report/query, previews and JSON helpers.
// No commit() call is made, so this runs identically under --preview, --propose and --agent checker
// (when run with --agent paper-reader or standalone).

let p = plan();
print(`plan ${p.name}: ${p.layers.len()} layer(s), ${p.sheets.len()} sheet(s), next_id ${p.next_id}`);

let summary = query("plan_summary");
let counts = summary.entity_counts;
print(`entities total=${counts.total} confirmed=${counts.confirmed} proposed=${counts.proposed}`);
for layer in p.layers {
    print(`layer ${layer.name} visible=${layer.visible} locked=${layer.locked}`);
}

// Preview a layer style change (zero side effects) and a deliberately bad command.
let preview_result = preview("layer.set", #{ name: "curves", visible: true });
print(`preview layer.set ok=${preview_result.ok} register=${preview_result.register}`);

let bad = preview("layers.set", #{});
print(`bad preview ok=${bad.ok} code=${bad.error.code}`);

// json_parse / json_stringify round-trip; argument as a JSON string also works.
let parsed = json_parse("{\"a\":[1,2,3],\"b\":\"x\"}");
print(json_stringify(parsed));
let from_string = preview("layer.set", "{\"name\":\"curves\",\"locked\":false}");
print(`preview from JSON string ok=${from_string.ok}`);

parsed.a.len()
