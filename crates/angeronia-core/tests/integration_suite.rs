use angeronia_core::forum::{
    install_crate_in_manifest, list_installed_crates, remove_crate_from_manifest,
    workspace_dependency_graph,
};
use angeronia_core::fs::{
    create_dir_at, create_file_at, delete_path, list_quick_files, read_file_content,
    read_workspace_tree, rename_path, write_file_content,
};
use angeronia_core::oracle::{extract_snippets, run_oracle_snippet};
use angeronia_core::pantheon::{
    ConflictResolution, analyze_framework_patterns, evaluate_pantheon, framework_snippets,
    load_all_extensions,
};
use angeronia_core::rust_tools::analyze_rust_structure;
use angeronia_core::search::{replace_in_workspace, search_workspace};
use angeronia_core::studio::format_structured_text;
use std::collections::HashMap;
use std::fs;

#[test]
fn end_to_end_fs_search_and_manifest_workflow() {
    let root = std::env::temp_dir().join("angeronia-e2e-suite");
    let _ = fs::remove_dir_all(&root);
    create_dir_at(&root).unwrap();

    let src_dir = root.join("src");
    create_dir_at(&src_dir).unwrap();
    let main_rs = src_dir.join("main.rs");
    create_file_at(&main_rs).unwrap();
    write_file_content(
        &main_rs,
        "fn main() {\n    println!(\"Ave Angeronia\");\n}\n",
    )
    .unwrap();

    let cargo_toml = root.join("Cargo.toml");
    write_file_content(
        &cargo_toml,
        "[package]\nname = \"e2e_demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n",
    )
    .unwrap();

    // Tree & Quick Open
    let tree = read_workspace_tree(&root).unwrap();
    assert!(tree.iter().any(|n| n.name == "Cargo.toml"));
    let quick = list_quick_files(&root);
    assert!(quick.iter().any(|q| q.name == "main.rs"));

    // Rename & read back (use lib.rs so Cargo recognizes the target for dependency graph)
    let renamed = src_dir.join("lib.rs");
    rename_path(&main_rs, &renamed).unwrap();
    assert!(
        read_file_content(&renamed)
            .unwrap()
            .contains("Ave Angeronia")
    );

    // Search & Replace
    let hits = search_workspace(&root, "Angeronia", false, true).unwrap();
    assert_eq!(hits.len(), 1);
    let rep = replace_in_workspace(&root, "Angeronia", "Imperium", false, true).unwrap();
    assert_eq!(rep.replacements_made, 1);

    // Forum manifest install / dep graph / remove
    install_crate_in_manifest(&root, "serde", "1.0", &["derive".to_string()], false).unwrap();
    let installed = list_installed_crates(&root).unwrap();
    assert_eq!(installed.len(), 1);
    remove_crate_from_manifest(&root, "serde", false).unwrap();
    assert!(list_installed_crates(&root).unwrap().is_empty());

    let graph = workspace_dependency_graph(&root).unwrap();
    assert!(graph.nodes.iter().any(|n| n.name == "e2e_demo"));

    delete_path(&root).unwrap();
    assert!(!root.exists());
}

#[test]
fn end_to_end_oracle_executes_real_rust_snippet() {
    let source = r#"
fn compute_secret() -> i32 { 21 * 2 }

fn main() {
    println!("Secret: {}", compute_secret());
}
"#;
    let snippets = extract_snippets(source).unwrap();
    let main_snip = snippets.iter().find(|s| s.name == "main").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let res = rt.block_on(run_oracle_snippet(source, &main_snip.id, None));
    assert!(res.success, "Oracle stderr: {}", res.stderr);
    assert!(res.stdout.contains("Secret: 42"));
}

#[test]
fn pantheon_and_deep_rust_analyzers_work_together() {
    let mut overrides = HashMap::new();
    overrides.insert("ext-leptos".to_string(), true);
    overrides.insert("ext-dioxus".to_string(), true);

    let exts = load_all_extensions(None, &overrides);
    assert!(exts.len() >= 14);
    assert!(!framework_snippets().is_empty());

    let report = evaluate_pantheon(
        &exts,
        None,
        &[ConflictResolution {
            conflict_id: "kb:Ctrl+Shift+W:ext-leptos:ext-dioxus".to_string(),
            winner_extension_id: "ext-leptos".to_string(),
        }],
    );
    assert!(!report.conflicts.is_empty());

    let sample = r#"
#[tauri::command]
fn ping() {}
trait Seal {}
impl Seal for () {}
unsafe fn danger() {}
"#;
    let fw = analyze_framework_patterns(sample);
    assert_eq!(fw.len(), 1);
    let st = analyze_rust_structure(sample).unwrap();
    assert_eq!(st.traits_and_impls.len(), 2);
    assert_eq!(st.unsafe_items.len(), 1);

    let formatted = format_structured_text("json", r#"{"ok":true}"#, false).unwrap();
    assert!(formatted.contains("\"ok\": true"));
}
