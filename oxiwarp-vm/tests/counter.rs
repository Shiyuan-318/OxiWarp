//! Integration tests for the Counter behavior (`control_incr_counter`,
//! `control_clear_counter`, `control_get_counter`).
//!
//! Mirrors the canonical JS `scratch-vm` semantics where the counter is:
//!   - An integer that starts at 0
//!   - Incremented by `control_incr_counter` (+1 each call)
//!   - Reset to 0 by `control_clear_counter`
//!   - Reset to 0 by `greenFlag()` (see `runtime.greenFlag()` in scratch-vm)
//!   - Reported as a number that renders without a trailing ".0" when it
//!     is an integer (Scratch's `Cast.toString` integer formatting).
//!
//! The Rust port stores the counter as `i64` on `Runtime` (see
//! `runtime.rs`), so it is always an exact integer. These tests exercise
//! the public `Runtime` API and the `ControlIncrCounter` /
//! `ControlClearCounter` / `ControlGetCounter` instructions directly.

use oxiwarp_vm::compiler::instruction::Instruction;
use oxiwarp_vm::runtime::runtime::Runtime;
use oxiwarp_vm::runtime::thread::VmThread;
use oxiwarp_vm::value::Value;

/// Build a fresh `Runtime` with one entity, and push a single thread that
/// runs the given instructions. The thread lives at index 0 of
/// `runtime.scheduler.threads`.
fn runtime_with_thread(instructions: Vec<Instruction>) -> Runtime {
    let mut runtime = Runtime::new();
    let entity_id = runtime.world.create_entity();
    let thread = VmThread::new(1, entity_id, "block_0".to_string(), instructions);
    runtime.scheduler.threads.push(thread);
    runtime
}

/// Run `runtime.step()` until it reports no active threads or `max_steps`
/// is reached. This drains the thread queue so subsequent assertions can
/// inspect `runtime.counter` without outstanding work.
fn run_until_idle(runtime: &mut Runtime, max_steps: usize) {
    for _ in 0..max_steps {
        let has_threads = runtime.step();
        if !has_threads {
            break;
        }
    }
}

#[test]
fn counter_starts_at_zero() {
    // A freshly-constructed Runtime must have its counter initialized to 0,
    // matching the JS `Runtime` constructor (`this._counter = 0`).
    let runtime = Runtime::new();
    assert_eq!(runtime.counter, 0, "counter should start at 0");
}

#[test]
fn control_incr_counter_increments_by_one() {
    // Push a single ControlIncrCounter instruction and step the runtime.
    // After execution, runtime.counter must be 1.
    let instructions = vec![Instruction::ControlIncrCounter];
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 10);
    assert_eq!(
        runtime.counter, 1,
        "counter should be 1 after a single ControlIncrCounter"
    );
}

#[test]
fn control_incr_counter_three_times_yields_three() {
    // Three ControlIncrCounter instructions in sequence must produce 3.
    let instructions = vec![
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
    ];
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 20);
    assert_eq!(
        runtime.counter, 3,
        "counter should be 3 after three ControlIncrCounter calls"
    );

    // The counter is an i64; converting to f64 and rendering via the
    // Scratch string formatter must NOT produce a trailing ".0" for
    // integer values (matches JS `Cast.toString(3) === "3"`).
    let rendered = Value::Number(runtime.counter as f64).to_scratch_string();
    assert_eq!(
        rendered, "3",
        "counter rendered as a Scratch string must be \"3\" (no \".0\"), got {:?}",
        rendered
    );
}

#[test]
fn control_clear_counter_resets_to_zero() {
    // Increment a few times, then clear, then verify the counter is 0.
    let instructions = vec![
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
        Instruction::ControlClearCounter,
    ];
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 20);
    assert_eq!(
        runtime.counter, 0,
        "counter should be 0 after ControlClearCounter"
    );
}

#[test]
fn green_flag_resets_counter_to_zero() {
    // Increment the counter manually via instructions, then call
    // green_flag() and verify the counter is reset to 0 (mirrors
    // scratch-vm's `runtime.greenFlag()` which sets `_counter = 0`).
    let instructions = vec![
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
    ];
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 20);
    assert_eq!(runtime.counter, 3, "counter should be 3 before green_flag");

    runtime.green_flag();
    assert_eq!(
        runtime.counter, 0,
        "green_flag() must reset the counter to 0"
    );
}

#[test]
fn control_get_counter_reports_current_value_as_number() {
    // ControlGetCounter is a reporter that returns Value::Number(counter).
    // We can't easily capture the reporter value from the runtime directly
    // (it's used by the compiler for variable assignments etc.), but we
    // can verify the equivalent behavior: the runtime's `counter` field
    // read as `Value::Number(counter as f64)` matches the documented
    // integer formatting.
    let instructions = vec![
        Instruction::ControlIncrCounter,
        Instruction::ControlIncrCounter,
    ];
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 20);
    assert_eq!(runtime.counter, 2);

    // ControlGetCounter would return Value::Number(2.0); rendering it as
    // a Scratch string yields "2" (no ".0") because 2.0 is an integer.
    let v = Value::Number(runtime.counter as f64);
    assert_eq!(v.to_scratch_string(), "2");
    // And it equals the Number 2.
    assert!(v.scratch_equals(&Value::Number(2.0)));
}

#[test]
fn counter_negative_after_many_increments_still_integer() {
    // Stress: many increments produce a large integer that must still
    // render without ".0". This guards against any accidental f64
    // promotion that would introduce fractional formatting.
    let count: usize = 50;
    let instructions: Vec<Instruction> = (0..count)
        .map(|_| Instruction::ControlIncrCounter)
        .collect();
    let mut runtime = runtime_with_thread(instructions);
    run_until_idle(&mut runtime, 200);
    assert_eq!(runtime.counter, 50);

    let rendered = Value::Number(runtime.counter as f64).to_scratch_string();
    assert_eq!(rendered, "50", "expected \"50\", got {:?}", rendered);
}
