//! Workflow trigger checks. `site/AGENTS.md` says the site deploy is manual
//! only; this test enforces it so the rule does not live only in prose.

use std::path::Path;

/// The trigger names under the top-level `on:` key, ignoring comments.
/// Only the simple block form (`on:` then indented `name:` lines) is
/// supported; anything else returns `None` so the test fails loudly.
fn triggers(workflow: &str) -> Option<Vec<String>> {
    let mut lines = workflow.lines().skip_while(|l| l.trim_end() != "on:");
    lines.next()?;
    let mut names = Vec::new();
    for line in lines {
        let code = line.split('#').next().unwrap_or("").trim_end();
        if code.trim().is_empty() {
            continue;
        }
        if !code.starts_with(' ') {
            break;
        }
        // Only direct children (2-space indent) are trigger names.
        if code.starts_with("  ") && !code.starts_with("   ") {
            let name = code.trim().trim_end_matches(':');
            names.push(name.split(':').next().unwrap_or(name).to_string());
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
        "deploy-site.yml must trigger only on workflow_dispatch. The site \
         deploy publishes to the live domain and needs owner authority \
         (AGENTS.md: no deploy without explicit owner authority). To deploy, \
         run the workflow by hand from the Actions tab; do not add push, \
         schedule or pull_request triggers."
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
