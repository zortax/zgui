//! The shared library ledger.
//!
//! The `dynamic_linking` feature of `zgui` links an application against `zgui-dylib`, one Rust
//! shared library that holds the crates below `zgui`. A crate that `zgui` names and the library
//! does not is linked into the application statically again. Nothing fails when that happens: the
//! application only links more slowly. So this check keeps the two lists equal.
//!
//! The library holds a crate only when its source names it, so every dependency also needs an
//! `extern crate` line in the library's crate root.
//!
//! The lists compare the workspace crates in `[dependencies]`, each with its target condition.
//! Procedural macro crates are left out, because nothing links them. The library itself is left
//! out of `zgui`'s list.

use std::collections::BTreeSet;

use crate::ledger::report::Report;
use crate::ledger::tree::Tree;
use crate::ledger::tree::member::Member;

/// The crate an application depends on.
const FACADE: &str = "zgui";

/// The shared library behind the facade's `dynamic_linking` feature.
const LIBRARY: &str = "zgui-dylib";

/// One linked dependency: the target condition of its table, and the crate.
type Edge = (Option<String>, String);

/// Runs the check.
pub(crate) fn check(tree: &Tree) -> Report {
    let mut report = Report::clean();
    let find = |name: &str| tree.members.iter().find(|member| member.name == name);
    let (Some(facade), Some(library)) = (find(FACADE), find(LIBRARY)) else {
        report.violation(
            "Cargo.toml",
            format!("the workspace has no `{FACADE}` or no `{LIBRARY}` member"),
        );
        return report;
    };

    let wanted = linked(tree, facade);
    let held = linked(tree, library);
    let at = library.manifest.rel_path.clone();

    for (target, name) in wanted.difference(&held) {
        report.violation(
            at.clone(),
            format!(
                "`{FACADE}` links `{name}`{} and `{LIBRARY}` does not, so the `dynamic_linking` \
                 feature links it statically",
                condition(target)
            ),
        );
    }
    for (target, name) in held.difference(&wanted) {
        report.violation(
            at.clone(),
            format!(
                "`{LIBRARY}` links `{name}`{} and `{FACADE}` does not",
                condition(target)
            ),
        );
    }

    let root = library.crate_root();
    for (_, name) in &held {
        let line = format!("extern crate {};", name.replace('-', "_"));
        let named = root.is_some_and(|file| file.text.lines().any(|text| text.trim() == line));
        if !named {
            report.violation(
                root.map_or_else(|| at.clone(), |file| file.rel_path.clone()),
                format!("`{LIBRARY}` depends on `{name}` and its crate root has no `{line}`"),
            );
        }
    }
    report
}

/// The workspace crates a member links, with their target conditions.
fn linked(tree: &Tree, member: &Member) -> BTreeSet<Edge> {
    member
        .manifest
        .normal_dependencies_by_target()
        .into_iter()
        .filter(|(_, dependency)| dependency.name != LIBRARY)
        .filter(|(_, dependency)| {
            tree.members
                .iter()
                .find(|other| other.name == dependency.name)
                .is_some_and(|other| !other.manifest.is_proc_macro())
        })
        .map(|(target, dependency)| (target, dependency.name))
        .collect()
}

/// The target condition as it reads in a message.
fn condition(target: &Option<String>) -> String {
    target
        .as_ref()
        .map_or_else(String::new, |target| format!(" for `{target}`"))
}
