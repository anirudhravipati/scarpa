//! UI command table, AutoCAD aliases and autocomplete used by the command line.
//! Commands map 1:1 to the same registry operations the agent calls through
//! `scarpa.command/1`; local commands (view, aids, files) are also typed commands.

#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub group: &'static str,
    pub syntax: &'static str,
    pub summary: &'static str,
}

/// Ordered for autocomplete: draw → modify → file → view → drafting → agent.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec { name: "LINE", aliases: &["L"], group: "Draw", syntax: "LINE [x1,y1 x2,y2 ...]", summary: "Draw line segments (Enter finishes; chains in the tool)" },
    CommandSpec { name: "PLINE", aliases: &["PL"], group: "Draw", syntax: "PLINE [x,y ...] [C]", summary: "Draw a polyline; C closes, Enter finishes" },
    CommandSpec { name: "ARC", aliases: &["A"], group: "Draw", syntax: "ARC [p1 p2 p3] | ARC C center start end", summary: "Three-point arc, or centre-start-end" },
    CommandSpec { name: "CIRCLE", aliases: &["C"], group: "Draw", syntax: "CIRCLE [center radius]", summary: "Circle by centre and radius" },
    CommandSpec { name: "ELLIPSE", aliases: &["EL"], group: "Draw", syntax: "ELLIPSE [center major-end minor]", summary: "Ellipse by centre, major axis and minor radius" },
    CommandSpec { name: "SPLINE", aliases: &["SPL"], group: "Draw", syntax: "SPLINE [x,y ...]", summary: "Clamped uniform B-spline from control points (interpolates endpoints only); Enter finishes" },
    CommandSpec { name: "RECTANG", aliases: &["REC"], group: "Draw", syntax: "RECTANG [x1,y1 x2,y2]", summary: "Rectangle as a closed polyline" },
    CommandSpec { name: "TEXT", aliases: &["TXT"], group: "Draw", syntax: "TEXT x,y [height_mm] text", summary: "Single-line text; default height 2.800 mm. Scripted form: a numeric token right after the point is the height; interactive TEXT asks for height separately" },
    CommandSpec { name: "MOVE", aliases: &["M"], group: "Modify", syntax: "MOVE | MOVE dx,dy", summary: "Move the selection by two points or a typed delta" },
    CommandSpec { name: "COPY", aliases: &["CO"], group: "Modify", syntax: "COPY | COPY dx,dy", summary: "Copy the selection by two points or a typed delta" },
    CommandSpec { name: "ROTATE", aliases: &["RO"], group: "Modify", syntax: "ROTATE | ROTATE angle [base]", summary: "Rotate the selection about a base point or its centre" },
    CommandSpec { name: "ERASE", aliases: &["E"], group: "Modify", syntax: "ERASE [id ...]", summary: "Erase selected entities, or pick / name them" },
    CommandSpec { name: "TRIM", aliases: &["TR"], group: "Modify", syntax: "TRIM | TRIM target cutter pickx,picky", summary: "Trim a line at its intersection with a cutter" },
    CommandSpec { name: "EXTEND", aliases: &["EX"], group: "Modify", syntax: "EXTEND | EXTEND id boundary pickx,picky", summary: "Extend a line to a boundary edge" },
    CommandSpec { name: "OFFSET", aliases: &["O", "F"], group: "Modify", syntax: "OFFSET | OFFSET distance id left|right", summary: "Offset an entity by an exact distance" },
    CommandSpec { name: "UNDO", aliases: &["U"], group: "Edit", syntax: "UNDO", summary: "Undo the last edit (in-memory plan snapshots)" },
    CommandSpec { name: "REDO", aliases: &[], group: "Edit", syntax: "REDO", summary: "Redo the last undone edit" },
    CommandSpec { name: "SAVE", aliases: &[], group: "File", syntax: "SAVE [path.scarpa]", summary: "Save the working plan (asks for a path on first save)" },
    CommandSpec { name: "OPEN", aliases: &[], group: "File", syntax: "OPEN path.scarpa", summary: "Open a binary .scarpa plan" },
    CommandSpec { name: "NEW", aliases: &[], group: "File", syntax: "NEW", summary: "Start a blank A3 plan" },
    CommandSpec { name: "HOME", aliases: &[], group: "File", syntax: "HOME", summary: "Return to the Start state (no plan open; asks before discarding unsaved edits)" },
    CommandSpec { name: "PLOT", aliases: &[], group: "File", syntax: "PLOT [out.svg] [--paper WxH]", summary: "Plot the plan to SVG through scarpa-loop render" },
    CommandSpec { name: "ZOOM", aliases: &["Z"], group: "View", syntax: "ZOOM [E|IN|OUT|factor]", summary: "Zoom extents, in, out or by a factor" },
    CommandSpec { name: "PAN", aliases: &["P"], group: "View", syntax: "PAN", summary: "Drag to pan; Esc exits. Wheel zooms at the cursor" },
    CommandSpec { name: "SELECT", aliases: &["SEL"], group: "View", syntax: "SELECT [id | kind:line | layer:walls | all]", summary: "Select entities; no arguments clears the selection" },
    CommandSpec { name: "SHEET", aliases: &["SH"], group: "View", syntax: "SHEET [list | use id|name|index | new name [w_mm h_mm] | model]", summary: "List/switch sheet tabs, create a sheet layout via sheet.create, or return to Model space" },
    CommandSpec { name: "VPORT", aliases: &["VP"], group: "View", syntax: "VPORT [list]", summary: "List viewports on the active sheet (viewport drag/resize/edit UI is deferred)" },
    CommandSpec { name: "LAYER", aliases: &["LA"], group: "Layers", syntax: "LAYER [list | new name [color] | on|off|lock|unlock name]", summary: "List, create and set layers" },
    CommandSpec { name: "ACCEPT", aliases: &["ACC"], group: "Agent", syntax: "ACCEPT [all | id ...]", summary: "Confirm proposed entities as issued (undoable)" },
    CommandSpec { name: "PROPERTIES", aliases: &["PR"], group: "View", syntax: "PROPERTIES", summary: "Open the Properties palette for the current selection" },
    CommandSpec { name: "PREFERENCES", aliases: &["PREF"], group: "View", syntax: "PREFERENCES", summary: "Open the Preferences panel (theme, speech models, voice, storage; Ctrl+,)" },
    CommandSpec { name: "THEME", aliases: &[], group: "View", syntax: "THEME [dark | light | toggle]", summary: "Switch Tokyonight dark / Catppuccin light" },
    CommandSpec { name: "GRID", aliases: &[], group: "Drafting", syntax: "GRID [on|off|toggle]", summary: "Grid display (F7)" },
    CommandSpec { name: "SNAP", aliases: &[], group: "Drafting", syntax: "SNAP [on|off|toggle]", summary: "Snap to the grid (F9)" },
    CommandSpec { name: "ORTHO", aliases: &[], group: "Drafting", syntax: "ORTHO [on|off|toggle]", summary: "Ortho constraint; hold Shift to override (F8)" },
    CommandSpec { name: "POLAR", aliases: &[], group: "Drafting", syntax: "POLAR [on|off|toggle] [15|30|45|90]", summary: "Polar tracking at 15/30/45/90 degrees (F10)" },
    CommandSpec { name: "OSNAP", aliases: &[], group: "Drafting", syntax: "OSNAP [on|off|toggle]", summary: "Running object snaps: endpoint, midpoint, centre, intersection, perpendicular, nearest (F3)" },
    CommandSpec { name: "OTRACK", aliases: &[], group: "Drafting", syntax: "OTRACK [on|off|toggle]", summary: "Object-snap tracking guides (F11)" },
    CommandSpec { name: "DYN", aliases: &[], group: "Drafting", syntax: "DYN [on|off|toggle]", summary: "Dynamic input boxes near the cursor (F12)" },
    CommandSpec { name: "LWT", aliases: &[], group: "Drafting", syntax: "LWT [on|off|toggle]", summary: "Display layer lineweights" },
    CommandSpec { name: "CYCLE", aliases: &[], group: "Drafting", syntax: "CYCLE [on|off|toggle]", summary: "Selection cycling when clicks hit overlapping entities" },
    CommandSpec { name: "ISOLATE", aliases: &[], group: "View", syntax: "ISOLATE [on|off|toggle]", summary: "Ghost everything except PROPOSED entities" },
    CommandSpec { name: "CLEAN", aliases: &[], group: "View", syntax: "CLEAN [on|off|toggle]", summary: "Clean Screen hides ribbon and palettes (Ctrl+0)" },
    CommandSpec { name: "HELP", aliases: &["?"], group: "Help", syntax: "HELP [command]", summary: "List commands and aliases" },
];

/// Case-insensitive lookup by canonical name or alias.
pub fn resolve(token: &str) -> Option<&'static CommandSpec> {
    let t = token.trim().to_ascii_uppercase();
    if t.is_empty() {
        return None;
    }
    COMMANDS.iter().find(|c| c.name == t || c.aliases.iter().any(|a| *a == t))
}

pub fn canonical(token: &str) -> Option<&'static str> {
    resolve(token).map(|c| c.name)
}

/// Suggestions for the first token of the command line (no suggestions once a space is typed).
/// Up to six, ordered: exact alias match, name prefix, alias prefix.
pub fn completions(prefix: &str) -> Vec<&'static CommandSpec> {
    let p = prefix.trim().to_ascii_uppercase();
    if p.is_empty() || prefix.chars().any(|c| c.is_whitespace()) {
        return Vec::new();
    }
    let mut scored: Vec<(u8, usize, &'static CommandSpec)> = Vec::new();
    for (i, c) in COMMANDS.iter().enumerate() {
        if c.name.starts_with(&p) {
            let score = if c.name == p { 0 } else { 1 };
            scored.push((score, i, c));
        } else if c.aliases.iter().any(|a| a.starts_with(&p)) {
            let score = if c.aliases.iter().any(|a| *a == p) { 0 } else { 2 };
            scored.push((score, i, c));
        }
    }
    scored.sort_by_key(|(s, i, _)| (*s, *i));
    scored.into_iter().take(6).map(|(_, _, c)| c).collect()
}

pub fn alias_text(c: &CommandSpec) -> String {
    if c.aliases.is_empty() {
        String::new()
    } else {
        format!("({})", c.aliases.join(", "))
    }
}

pub fn help_lines() -> Vec<String> {
    let mut v = Vec::new();
    v.push("Scarpa command line — AutoCAD aliases kept; PL = polyline, P = pan.".to_string());
    for c in COMMANDS {
        let al = if c.aliases.is_empty() { String::new() } else { format!(" [{}]", c.aliases.join(",")) };
        v.push(format!("{:<9}{:<10} {}", c.name, al, c.summary));
    }
    v.push("Tool input: x,y · @dx,dy · length<angle · bare length along cursor · Enter confirms/finishes · Esc cancels.".to_string());
    v
}

pub fn help_for(c: &CommandSpec) -> String {
    let al = alias_text(c);
    let alias = if al.is_empty() { String::new() } else { format!(" {al}") };
    format!("{}{} — {} · {}", c.name, alias, c.syntax, c.summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_keep_the_decided_meanings() {
        assert_eq!(canonical("l"), Some("LINE"));
        assert_eq!(canonical("PL"), Some("PLINE"));
        assert_eq!(canonical("P"), Some("PAN"));
        assert_eq!(canonical("C"), Some("CIRCLE"));
        assert_eq!(canonical("REC"), Some("RECTANG"));
        assert_eq!(canonical("EL"), Some("ELLIPSE"));
        assert_eq!(canonical("SPL"), Some("SPLINE"));
        assert_eq!(canonical("TXT"), Some("TEXT"));
        assert_eq!(canonical("M"), Some("MOVE"));
        assert_eq!(canonical("CO"), Some("COPY"));
        assert_eq!(canonical("RO"), Some("ROTATE"));
        assert_eq!(canonical("TR"), Some("TRIM"));
        assert_eq!(canonical("EX"), Some("EXTEND"));
        assert_eq!(canonical("O"), Some("OFFSET"));
        assert_eq!(canonical("F"), Some("OFFSET"));
        assert_eq!(canonical("E"), Some("ERASE"));
        assert_eq!(canonical("U"), Some("UNDO"));
        assert_eq!(canonical("LA"), Some("LAYER"));
        assert_eq!(canonical("Z"), Some("ZOOM"));
        assert_eq!(canonical("PLOT"), Some("PLOT"));
        assert_eq!(canonical("?"), Some("HELP"));
        assert_eq!(canonical("nonsense"), None);
    }

    #[test]
    fn every_alias_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for c in COMMANDS {
            assert!(seen.insert(c.name.to_string()), "duplicate name {}", c.name);
            for a in c.aliases {
                assert!(seen.insert(a.to_string()), "duplicate alias {a}");
            }
        }
    }

    #[test]
    fn completions_rank_exact_alias_then_name_prefix() {
        let pl = completions("pl");
        assert_eq!(pl[0].name, "PLINE");
        assert!(pl.iter().any(|c| c.name == "PLOT"));
        let l = completions("L");
        assert_eq!(l[0].name, "LINE");
        assert!(l.iter().any(|c| c.name == "LAYER"));
        // Once arguments begin there are no command completions.
        assert!(completions("line 0,0").is_empty());
        assert!(completions("").is_empty());
        assert!(completions("zzz").is_empty());
        assert!(completions("re").iter().any(|c| c.name == "RECTANG"));
        assert!(completions("re").iter().any(|c| c.name == "REDO"));
    }

    #[test]
    fn help_lists_all_commands() {
        let lines = help_lines();
        assert!(lines.len() >= COMMANDS.len());
        assert!(lines.iter().any(|l| l.contains("PL") && l.contains("PLINE")));
        assert!(help_for(resolve("P").unwrap()).contains("PAN"));
    }
}
