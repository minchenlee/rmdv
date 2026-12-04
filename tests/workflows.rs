//! Workflow trigger checks. `site/AGENTS.md` says the site deploy is manual
//! only; this test enforces it so the rule does not live only in prose.

use std::path::Path;

/// The trigger names under the top-level `on:` key, ignoring comments.
/// Only the block form (`on:` alone on a line, then indented `name:` lines)
/// is supported. Anything this scan cannot read with confidence returns
/// `None`, so the test fails loudly instead of passing by accident: no
/// top-level `on:` line, more than one, or a tab in the indentation.
fn triggers(workflow: &str) -> Option<Vec<String>> {
    let code = |line: &str| line.split('#').next().unwrap_or("").trim_end().to_string();
    let lines: Vec<String> = workflow.lines().map(code).collect();
    if lines
        .iter()
        .any(|l| l.trim_start_matches(' ').starts_with('\t'))
    {
        return None;
    }
    // Any column-0 spelling of the `on` key (quoted, `true`, inline) other
    // than exactly one plain `on:` line makes the file ambiguous to this scan.
    let is_on_key = |l: &str| {
        ["on:", "\"on\":", "'on':", "true:", "on :"]
            .iter()
            .any(|k| l.starts_with(k))
    };
    let tops: Vec<usize> = (0..lines.len()).filter(|&i| is_on_key(&lines[i])).collect();
    if tops.len() != 1 || lines[tops[0]] != "on:" {
        return None;
    }
    let mut names = Vec::new();
    let mut child_indent = None;
    for line in &lines[tops[0] + 1..] {
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            break;
        }
        let want = *child_indent.get_or_insert(indent);
        if indent < want {
            return None;
        }
        if indent == want {
            // A trigger line is exactly `name:`; anything after the colon
            // (a scalar such as `workflow_dispatch:push`) is not a trigger.
            let name = line.trim().strip_suffix(':')?;
            if name.contains(':') || name.contains(' ') {
                return None;
            }
            names.push(name.to_string());
        }
    }
    Some(names)
}

#[test]
fn deploy_site_runs_only_by_hand() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/deploy-site.yml");
    let text = std::fs::read_to_string(&path).expect("read deploy-site.yml");
    let found = triggers(&text).expect("deploy-site.yml has a block-form `on:` key");
    assert_eq!(
        found,
        vec!["workflow_dispatch".to_string()],
        "deploy-site.yml must trigger only on workflow_dispatch. A deploy \
         publishes to the live domain and needs explicit owner authority \
         (AGENTS.md). The owner deploys by hand (see site/AGENTS.md); do not \
         add push, schedule or pull_request triggers."
    );
}

#[test]
fn the_trigger_scan_sees_an_uncommented_push() {
    let workflow = "name: x\non:\n  push:\n    branches: [main]\n  # schedule:\n  workflow_dispatch:\njobs:\n  a:\n";
    assert_eq!(
        triggers(workflow),
        Some(vec!["push".to_string(), "workflow_dispatch".to_string()])
    );
}

#[test]
fn the_trigger_scan_refuses_what_it_cannot_read() {
    // A second column-0 `on:` (e.g. inside a multiline string) is ambiguous.
    let twice = "name: \"x\non:\n  workflow_dispatch:\"\non:\n  push:\n";
    assert_eq!(triggers(twice), None);
    // A tab in the indentation.
    let tab = "on:\n  workflow_dispatch:\n\tpush:\n";
    assert_eq!(triggers(tab), None);
    // The inline form has no `on:` line on its own.
    assert_eq!(triggers("on: [push]\n"), None);
    // A quoted `on` key beside the plain one, and a scalar after the colon.
    assert_eq!(
        triggers("'on':\n  push:\non:\n  workflow_dispatch:\n"),
        None
    );
    assert_eq!(triggers("on:\n  workflow_dispatch:push\n"), None);
    // Valid block forms: a trailing comment and four-space indentation.
    let four = "on: # manual only\n    workflow_dispatch:\njobs:\n";
    assert_eq!(triggers(four), Some(vec!["workflow_dispatch".to_string()]));
}
