//! End-to-end (E2E) parity test: drive the runtime through a green-flag
//! invocation and verify motion state can be queried without panicking.
//!
//! The canonical JS `scratch-vm` exposes a `runtime.greenFlag()` -> `step()`
//! loop that advances thread execution. This test mirrors that flow against
//! the Rust port using the public API
//! `oxiwarp_vm::runtime::runtime::Runtime`.
//!
//! NOTE: A true parity assertion (matching exact x/y/direction against a
//! JS-generated snapshot) is not yet possible because we have no
//! machine-generated baseline. For now we verify the runtime can be
//! started, stepped, and queried without panicking, and that the sprite
//! remains at its initial position when the project has no motion blocks.
//!
//! Tests are skipped gracefully when the `scratch-vm-develop` fixtures are
//! not present.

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

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("scratch-vm-develop")
        .join("test")
        .join("fixtures")
        .join(name)
}

/// Parse and load an `.sb3` fixture into a fresh `Runtime`. Returns `None`
/// when the fixture is missing (so the caller can skip the test).
fn load_fixture(name: &str) -> Option<Runtime> {
    let path = fixture_path(name);
    if !path.exists() {
        eprintln!("[parity_motion] skipping: fixture {:?} not found", path);
        return None;
    }
    let json = read_sb3_project_json(&path);
    let project: Sb3Project = parse_project(&json).expect("failed to parse project.json");
    let mut runtime = Runtime::new();
    load_project_into_runtime(project, &mut runtime).expect("failed to load project into runtime");
    Some(runtime)
}

/// Run `step()` in a loop until the runtime reports no running threads or
/// the step cap is reached. Returns the number of steps actually executed.
fn run_until_idle(runtime: &mut Runtime, max_steps: usize) -> usize {
    let mut steps = 0usize;
    while steps < max_steps {
        let has_threads = runtime.step();
        steps += 1;
        if !has_threads {
            break;
        }
    }
    steps
}

#[test]
fn green_flag_default_sb3_does_not_panic() {
    let mut runtime = match load_fixture("default.sb3") {
        Some(r) => r,
        None => return,
    };

    // Snapshot the initial transform of Sprite1 so we can confirm stability.
    let sprite_id = runtime
        .world
        .find_entity_by_name("Sprite1")
        .expect("Sprite1 should be loaded");
    let initial = runtime
        .world
        .get_transform(sprite_id)
        .cloned()
        .expect("Sprite1 should have a transform");
    assert_eq!(initial.x, 0.0);
    assert_eq!(initial.y, 0.0);
    assert_eq!(initial.direction, 90.0);

    runtime.green_flag();
    // default.sb3 has no `when green flag` scripts, so there should be no
    // threads to execute. The runtime must remain in a stable state and
    // querying must not panic.
    let steps = run_until_idle(&mut runtime, 1000);
    // With no threads, the first step should report no active threads.
    assert_eq!(
        steps, 1,
        "expected a single step when no threads are running"
    );

    // Sprite1 must remain at its initial position because there are no
    // motion blocks to execute.
    let after = runtime
        .world
        .get_transform(sprite_id)
        .expect("Sprite1 transform should still be present");
    assert_eq!(after.x, initial.x, "x should be unchanged");
    assert_eq!(after.y, initial.y, "y should be unchanged");
    assert_eq!(after.direction, initial.direction, "direction should be unchanged");
}

#[test]
fn green_flag_edge_triggered_hat_sb3_does_not_panic() {
    let mut runtime = match load_fixture("edge-triggered-hat.sb3") {
        Some(r) => r,
        None => return,
    };

    // This fixture contains edge-triggered hat blocks. We only verify that
    // green_flag() + a bounded step loop completes without panicking.
    // Exact end-state assertions are deferred until a JS baseline snapshot
    // is available.
    runtime.green_flag();
    let _steps = run_until_idle(&mut runtime, 1000);

    // The runtime should still be queryable: pick any sprite and confirm
    // its transform is well-formed (direction in [0, 360) after normalization
    // is not guaranteed here, so we only assert finite-ness).
    for entity_id in runtime.world.entity_ids() {
        if let Some(t) = runtime.world.get_transform(entity_id) {
            assert!(t.x.is_finite(), "x must be finite");
            assert!(t.y.is_finite(), "y must be finite");
            assert!(t.direction.is_finite(), "direction must be finite");
            assert!(t.size.is_finite(), "size must be finite");
        }
    }
}

#[test]
fn green_flag_top_level_reporters_sb3_does_not_panic() {
    let mut runtime = match load_fixture("top-level-reporters.sb3") {
        Some(r) => r,
        None => return,
    };

    runtime.green_flag();
    let _steps = run_until_idle(&mut runtime, 1000);

    // Smoke assertion: every entity should still have a transform component
    // after stepping.
    for entity_id in runtime.world.entity_ids() {
        assert!(
            runtime.world.get_transform(entity_id).is_some(),
            "entity {:?} lost its transform after stepping",
            entity_id
        );
    }
}
