//! archrules checks its own crates. The core is the crate `archrules_core`. The crate `archrules`
//! has the Rust front end in `archrules::rust` and the binding, which is the crate root with
//! `archrules::baseline`, `archrules::group`, `archrules::items`,
//! `archrules::layers` and `archrules::onion`. The crate
//! `archrules_wasm` gives the core to other languages. The crate `xtask` has the tasks of the
//! repository.

use std::sync::LazyLock;

use archrules::{
    all, all_except, any_of, layers, rule, unsafe_code, Detail, Visibility, Workspace,
};

static ARCHRULES: LazyLock<Workspace> = LazyLock::new(|| {
    Workspace::options(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .resolving_members()
        .members([
            "crates/archrules-core",
            "crates/archrules",
            "crates/archrules-wasm",
        ])
        .load()
        .unwrap()
});

/// The tasks of the repository, which no crate of the library uses.
static XTASK: LazyLock<Workspace> = LazyLock::new(|| {
    Workspace::options(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
        .members(["xtask"])
        .load()
        .unwrap()
});

const ROOTS: [&str; 3] = ["archrules_core", "archrules", "archrules_wasm"];

const OPERATING_SYSTEM: [&str; 6] = [
    "std::process",
    "std::net",
    "std::fs",
    "std::thread",
    "std::time",
    "std::env",
];

const BUILT_IN_CHECKS: [&str; 5] = [
    "archrules_core::lengths",
    "archrules_core::uses",
    "archrules_core::cycles",
    "archrules_core::reach",
    "archrules_core::demands",
];

const BINDING: [&str; 7] = [
    "archrules",
    "archrules::baseline",
    "archrules::diagram",
    "archrules::group",
    "archrules::items",
    "archrules::layers",
    "archrules::onion",
];

#[test]
fn the_core_does_not_know_a_language() {
    rule("the core does not know a language")
        .modules(any_of(["archrules_core::**"]))
        .must_only_use(any_of(["std", "core", "alloc", "archrules_core"]))
        // The proofs that `cargo kani` checks use the library of Kani.
        .except_under_cfg("kani")
        .check(&ARCHRULES);
}

#[test]
fn the_core_does_not_use_the_operating_system() {
    rule("the core does not use the operating system")
        .modules(any_of(["archrules_core::**"]))
        .must_not_use(any_of(OPERATING_SYSTEM))
        .check(&ARCHRULES);
}

#[test]
fn patterns_and_the_model_do_not_use_evaluation() {
    rule("patterns and the model do not use evaluation")
        .modules(any_of([
            "archrules_core::pattern::**",
            "archrules_core::model::**",
        ]))
        .must_not_use(any_of(["archrules_core::eval", "archrules_core::report"]))
        .check(&ARCHRULES);
}

/// The built-in constraints and demands are checks like the checks of a user. They use what
/// the core exports: not the index, not the checks of patterns behind `Setup`, and not the
/// filters behind `Scope`.
#[test]
fn the_built_in_checks_use_what_a_check_of_the_user_can_use() {
    rule("the built-in checks use what a check of the user can use")
        .modules(any_of(BUILT_IN_CHECKS))
        .must_only_use(any_of([
            "std",
            "core",
            "alloc",
            "archrules_core::check",
            "archrules_core::item_check",
            "archrules_core::graph",
            "archrules_core::error",
            "archrules_core::model",
            "archrules_core::pattern",
            "archrules_core::rule",
            "archrules_core::violation",
            "archrules_core::cycles",
        ]))
        .check(&ARCHRULES);
    // Everything that these modules may use by a path is exported.
    rule("what a check uses is exported")
        .items(any_of([
            "archrules_core::check",
            "archrules_core::item_check",
            "archrules_core::error",
        ]))
        .with_visibility([Visibility::PubCrate, Visibility::PubRestricted])
        .must_not_exist()
        .check(&ARCHRULES);
}

#[test]
fn only_sources_reads_the_file_system_in_the_front_end() {
    rule("only sources reads the file system in the front end")
        .modules(any_of(["archrules::rust::**"]).except(["archrules::rust::sources::**"]))
        .must_not_use(any_of(
            OPERATING_SYSTEM
                .iter()
                .filter(|path| **path != "std::thread"),
        ))
        .check(&ARCHRULES);
}

#[test]
fn only_workers_starts_threads() {
    rule("only workers starts threads")
        .modules(all_except(["archrules::rust::workers::**"]))
        // `thread_local!` and its `LocalKey::with` start no thread.
        .must_not_use(any_of([
            "std::thread::spawn",
            "std::thread::scope",
            "std::thread::Builder",
        ]))
        .check(&ARCHRULES);
}

#[test]
fn name_resolution_does_not_read_syntax() {
    rule("name resolution does not read syntax")
        .modules(any_of(["archrules::rust::scope::**"]))
        .must_not_use(any_of([
            "syn",
            "proc_macro2",
            "archrules::rust::load",
            "archrules::rust::extract",
            "archrules::rust::macros",
            "archrules::rust::sources",
            "archrules::rust::syntax",
        ]))
        .check(&ARCHRULES);
}

#[test]
fn the_tables_and_the_macro_parser_stand_alone() {
    rule("the tables and the macro parser stand alone")
        .modules(any_of([
            "archrules::rust::tables::**",
            "archrules::rust::macros::**",
        ]))
        .must_not_use(any_of([
            "archrules::rust::load",
            "archrules::rust::extract",
            "archrules::rust::scope",
            "archrules::rust::sources",
        ]))
        .check(&ARCHRULES);
}

#[test]
fn the_front_end_uses_only_the_core_and_the_parser() {
    rule("the front end uses only the core and the parser")
        .modules(any_of(["archrules::rust::**"]))
        .must_only_use(any_of([
            "std",
            "syn",
            "proc_macro2",
            "archrules_core",
            "archrules::rust",
        ]))
        .except_under_cfg("kani")
        .check(&ARCHRULES);
}

#[test]
fn the_binding_does_not_parse() {
    rule("the binding does not parse")
        .modules(any_of(BINDING))
        .must_not_use(any_of([
            "syn",
            "proc_macro2",
            "std::process",
            "std::net",
            "std::thread",
        ]))
        .check(&ARCHRULES);
}

#[test]
fn only_the_baseline_and_the_diagram_file_read_and_write_files_in_the_binding() {
    rule("only the baseline and the diagram file read and write files in the binding")
        .modules(any_of([
            "archrules",
            "archrules::group",
            "archrules::items",
            "archrules::layers",
            "archrules::onion",
        ]))
        .must_not_use(any_of(["std::fs", "std::env"]))
        .check(&ARCHRULES);
}

#[test]
fn the_parts_of_each_crate_form_no_cycle() {
    rule("the parts of the core form no cycle")
        .modules(all_except(["archrules_core"]))
        .must_be_acyclic_between(any_of(["archrules_core::*"]))
        .except_in_test_code()
        .check(&ARCHRULES);
    // The front end is one part of the binding here.
    rule("the parts of the binding form no cycle")
        .modules(any_of(["archrules::*", "archrules::rust::**"]))
        .must_be_acyclic_between(any_of(["archrules::*"]))
        .except_in_test_code()
        .check(&ARCHRULES);
    rule("the parts of the front end form no cycle")
        .modules(any_of(["archrules::rust::**"]).except(["archrules::rust"]))
        .must_be_acyclic_between(any_of(["archrules::rust::*"]))
        .except_in_test_code()
        .check(&ARCHRULES);
}

#[test]
fn the_parts_are_layers_and_the_core_reaches_no_file() {
    // As a target, `crate` would cover the whole crate, so the binding layer names only its
    // modules below the root. The allow-lists of the core and of the front end keep both away
    // from the items of the root.
    layers("the parts")
        .layer(
            "binding",
            any_of([
                "archrules::baseline",
                "archrules::diagram",
                "archrules::group",
                "archrules::items",
                "archrules::layers",
                "archrules::onion",
            ]),
        )
        .layer("front end", any_of(["archrules::rust::**"]))
        .layer("core", any_of(["archrules_core::**"]))
        .check(&ARCHRULES);
    rule("the core reaches no file")
        .modules(any_of(["archrules_core::**"]))
        .must_not_reach(any_of(["std::fs", "std::env", "std::process"]))
        .check(&ARCHRULES);
}

/// A `pub` item that no other crate can name is not public: it is `pub(crate)`.
#[test]
fn every_public_item_is_exported() {
    rule("every public item is exported")
        .items(all())
        .with_visibility([Visibility::Pub])
        .must_be_exported()
        .check(&ARCHRULES);
}

#[test]
fn the_tasks_of_the_repository_stand_apart() {
    rule("the tasks use only the standard library and the JSON reader")
        .modules(all())
        .must_only_use(any_of(["std", "core", "alloc", "serde_json", "xtask"]))
        .check(&XTASK);
    rule("the parts of the tasks form no cycle")
        .modules(all())
        .must_be_acyclic_between(any_of(["xtask::*"]))
        .except_in_test_code()
        .check(&XTASK);
    rule("the list of mutations and the schemata are data")
        .modules(any_of(["xtask::mutants::list", "xtask::mutants::schemata"]))
        .must_not_use(any_of(["std::fs", "std::process", "std::env"]))
        .check(&XTASK);
    rule("the version bump starts no process")
        .modules(any_of(["xtask::bump"]))
        .must_not_use(any_of(["std::process"]))
        .check(&XTASK);
}

#[test]
fn every_module_is_used_and_reachable_from_the_crate_root() {
    // Nothing uses a module of tests or proofs, and the ready-made rules are for users.
    rule("every module is used")
        .modules(all_except(
            ROOTS.iter().copied().chain(["**::tests", "**::proofs"]),
        ))
        .must_be_used()
        .except_in_test_code()
        .check(&ARCHRULES);
    rule("every module is reachable from the crate root")
        .modules(all_except(["**::tests", "**::proofs"]))
        .must_be_reachable_from(any_of(ROOTS))
        .except_in_test_code()
        .check(&ARCHRULES);
}

#[test]
fn no_unsafe_code() {
    // The WebAssembly interface reads and writes memory that JavaScript hands over.
    rule("no unsafe code outside the WebAssembly interface")
        .modules(all_except(["archrules_wasm::**"]))
        .must_not_contain(unsafe_code())
        .check(&ARCHRULES);
}

#[test]
fn the_webassembly_interface_uses_only_the_core() {
    rule("the WebAssembly interface uses only the core")
        .modules(any_of(["archrules_wasm::**"]))
        .must_only_use(any_of([
            "std",
            "core",
            "alloc",
            "archrules_core",
            "archrules_wasm",
        ]))
        .except_under_cfg("kani")
        .check(&ARCHRULES);
}

/// A rule that passes proves little. These must find the uses that the rules above allow.
#[test]
fn the_rules_above_can_fail() {
    let files = rule("probe")
        .modules(any_of(["archrules::rust::sources"]))
        .must_not_use(any_of(["std::fs"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(!files.is_empty());

    let layers = rule("probe")
        .modules(any_of(["archrules_core::eval"]))
        .must_not_use(any_of(["archrules_core::pattern", "archrules_core::model"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(!layers.is_empty());

    let built_in = rule("probe")
        .modules(any_of(BUILT_IN_CHECKS))
        .must_not_use(any_of(["archrules_core::check", "archrules_core::graph"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(!built_in.is_empty());
    let framework = rule("probe")
        .modules(any_of(["archrules_core::check", "archrules_core::items"]))
        .must_only_use(any_of(["std", "archrules_core::model"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(!framework.is_empty());

    let front_end = rule("probe")
        .modules(any_of(["archrules::rust::**"]))
        .must_not_use(any_of(["syn", "archrules_core"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(!front_end.is_empty());

    let tasks = rule("probe")
        .modules(any_of(["xtask::wasm", "xtask::mutants"]))
        .must_not_use(any_of(["std::process", "std::fs"]))
        .evaluate(&XTASK)
        .unwrap();
    assert!(!tasks.is_empty());

    // The groups of the binding reach the file system through the baseline.
    let chain = rule("probe")
        .modules(any_of(["archrules::group"]))
        .must_not_reach(any_of(["std::fs"]))
        .evaluate(&ARCHRULES)
        .unwrap();
    assert!(
        matches!(&chain[0].detail, Detail::Reaches { steps, end } if !steps.is_empty() && end.unit.join("::") == "archrules::baseline")
    );
}
