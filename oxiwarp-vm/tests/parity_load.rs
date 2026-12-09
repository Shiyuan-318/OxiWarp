//! End-to-end (E2E) parity test: load real `.sb3` fixture projects exported
//! by the canonical JS `scratch-vm` and verify the loader populates the
//! runtime with sprites, variables, and lists.
//!
//! This is a smoke test that exercises the public API
//! `oxiwarp_vm::project::sb3::{parse_project, load_project_into_runtime}`
//! together with `oxiwarp_vm::runtime::runtime::Runtime`.
//!
//! Tests are skipped gracefully when the `scratch-vm-develop` fixtures are
//! not present (so this does not fail in environments that lack the
//! reference repository).

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use oxiwarp_vm::project::sb3::{load_project_into_runtime, parse_project};
use oxiwarp_vm::project::types::Sb3Project;
use oxiwarp_vm::runtime::runtime::Runtime;

/// Read an `.sb3` file (which is a ZIP archive) and return the contents of
/// `project.json` as a `String`.
fn read_sb3_project_json(path: &PathBuf) -> String {
    let file = File::open(path).expect("failed to open .sb3 file");
    let mut archive = zip::ZipArchive::new(file).expect("failed to read ZIP archive");
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .expect("failed to read ZIP entry");
        if entry.name() == "project.json" {
            let mut project_json = String::new();
            entry
                .read_to_string(&mut project_json)
                .expect("failed to read project.json");
            return project_json;
        }
    }
    panic!("project.json not found in .sb3 archive");
}

/// Resolve the path to a fixture file under `scratch-vm-develop/test/fixtures`.
fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("scratch-vm-develop")
        .join("test")
        .join("fixtures")
        .join(name)
}

/// Helper: parse and load an `.sb3` fixture into a fresh `Runtime`.
/// Returns `None` if the fixture is missing (so the test can be skipped).
fn load_fixture(name: &str) -> Option<Runtime> {
    let path = fixture_path(name);
    if !path.exists() {
        eprintln!("[parity_load] skipping: fixture {:?} not found", path);
        return None;
    }
    let json = read_sb3_project_json(&path);
    let project: Sb3Project = parse_project(&json).expect("failed to parse project.json");
    let mut runtime = Runtime::new();
    load_project_into_runtime(project, &mut runtime).expect("failed to load project into runtime");
    Some(runtime)
}

#[test]
fn load_default_sb3() {
    let runtime = match load_fixture("default.sb3") {
        Some(r) => r,
        None => return,
    };

    // The default project contains the Stage and one sprite (Sprite1).
    let entity_count = runtime.world.entity_ids().len();
    assert!(
        entity_count >= 2,
        "expected at least 2 entities (stage + sprite), got {}",
        entity_count
    );

    // The Stage should be present and marked as `is_stage`.
    let stage_id = runtime.world.find_stage();
    assert!(stage_id.is_some(), "stage entity should be loaded");

    // Sprite1 should be findable by name.
    let sprite1 = runtime.world.find_entity_by_name("Sprite1");
    assert!(sprite1.is_some(), "Sprite1 should be loaded");

    // The default Sprite1 starts at (0, 0) with direction 90.
    if let Some(id) = sprite1 {
        let transform = runtime
            .world
            .get_transform(id)
            .expect("Sprite1 should have a transform");
        assert_eq!(transform.x, 0.0);
        assert_eq!(transform.y, 0.0);
        assert_eq!(transform.direction, 90.0);
        assert_eq!(transform.size, 100.0);
    }

    // The Stage should hold a single variable named "my variable" with value 0.
    if let Some(stage) = stage_id {
        let vars = runtime
            .world
            .get_variables(stage)
            .expect("stage should have a Variables component");
        let my_var = vars.vars.get("my variable");
        assert!(my_var.is_some(), "stage should have 'my variable'");
        if let Some(val) = my_var {
            match val {
                oxiwarp_vm::value::Value::Number(n) => {
                    assert_eq!(*n, 0.0, "my variable should be 0");
                }
                other => panic!("expected Number, got {:?}", other),
            }
        }
    }
}

#[test]
fn load_variable_characters_sb3() {
    let runtime = match load_fixture("variable_characters.sb3") {
        Some(r) => r,
        None => return,
    };
    // Smoke test: project should load and expose at least the stage.
    assert!(
        runtime.world.entity_ids().len() >= 1,
        "expected at least one entity"
    );
    assert!(runtime.world.find_stage().is_some(), "stage should be loaded");
}

#[test]
fn load_comments_sb3() {
    let runtime = match load_fixture("comments.sb3") {
        Some(r) => r,
        None => return,
    };
    assert!(
        runtime.world.entity_ids().len() >= 1,
        "expected at least one entity"
    );
    assert!(runtime.world.find_stage().is_some(), "stage should be loaded");
}

#[test]
fn load_cloud_variables_simple_sb3() {
    let runtime = match load_fixture("cloud_variables_simple.sb3") {
        Some(r) => r,
        None => return,
    };
    assert!(
        runtime.world.entity_ids().len() >= 1,
        "expected at least one entity"
    );
    assert!(runtime.world.find_stage().is_some(), "stage should be loaded");
}

#[test]
fn load_monitors_sb3() {
    let runtime = match load_fixture("monitors.sb3") {
        Some(r) => r,
        None => return,
    };
    assert!(
        runtime.world.entity_ids().len() >= 1,
        "expected at least one entity"
    );
    assert!(runtime.world.find_stage().is_some(), "stage should be loaded");
}

#[test]
fn load_edge_triggered_hat_sb3() {
    let runtime = match load_fixture("edge-triggered-hat.sb3") {
        Some(r) => r,
        None => return,
    };
    assert!(
        runtime.world.entity_ids().len() >= 1,
        "expected at least one entity"
    );
    assert!(runtime.world.find_stage().is_some(), "stage should be loaded");
}
