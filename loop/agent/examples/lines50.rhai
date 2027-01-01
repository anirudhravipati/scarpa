// Lines50 — code-mode example: queue 50 horizontal guide lines as ONE proposal batch.
//
// Run under the default confirm policy (or with --agent drafter): preview() has zero side
// effects and commit() only queues commands into the script's single pending proposal; the plan
// file is never written by the script. Under --permissions auto --allow-command drawing.line.create
// the commands execute directly through the permission gate instead.
//
// Args may be Rhai maps (#{ ... }) or JSON strings; host functions return Rhai maps.

let layer = "curves";
let count = 50;
let step = 2000;         // 2 mm spacing in micrometres
let x1 = 400000;         // 400 mm
let x2 = 460000;         // 460 mm
let queued = 0;
let committed = 0;
let skipped = 0;
let proposal_id = "";
let first_id = "";
let mode = "";

// Confirm the target layer accepts a line before proposing anything.
let probe = preview("drawing.line.create", #{ layer: layer, a_um: [x1, 0], b_um: [x2, 0] });
if !probe.ok {
    print(`cannot draw on layer ${layer}: ${probe.error.code}: ${probe.error.message}`);
} else {
    for i in 0..count {
        let args = #{ layer: layer, a_um: [x1, i * step], b_um: [x2, i * step] };
        // preview is cached per plan hash + command + args, so commit reuses this preview.
        let p = preview("drawing.line.create", args);
        if p.ok {
            if first_id == "" {
                first_id = p.change.affected_ids[0];
            }
            let r = commit("drawing.line.create", args);
            if r.ok {
                mode = r.mode;
                if r.mode == "proposal" {
                    queued += 1;
                    proposal_id = r.proposal_id;
                } else {
                    committed += 1;
                }
            } else {
                skipped += 1;
                print(`commit refused at ${i}: ${r.error.code}: ${r.error.message}`);
            }
        } else {
            skipped += 1;
            print(`preview refused at ${i}: ${p.error.code}: ${p.error.message}`);
        }
    }
    if mode == "proposal" {
        print(`queued ${queued} line commands in one pending proposal ${proposal_id} (first previewed id ${first_id}); skipped ${skipped}; plan file unchanged`);
    } else {
        print(`committed ${committed} line commands directly under policy auto (first previewed id ${first_id}); skipped ${skipped}`);
    }
}
