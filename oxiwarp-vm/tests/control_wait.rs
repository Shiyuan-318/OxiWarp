//! Integration tests for the `ControlWait` instruction's yield behavior.
//!
//! Mirrors the canonical JS `scratch-vm` semantics where `control_wait`
//! ALWAYS yields at least once via `util.yield()`, even when the duration
//! is 0 or negative. See `src/blocks/scratch3_control.js` in scratch-vm:
//!   ```
//!   const duration = Math.max(0, 1000 * Cast.toNumber(args.DURATION));
//!   util.yield();      // always yield at least once
//!   util.startTimer(duration);
//!   ```
//!
//! These tests construct a `Runtime` directly, push a `VmThread` whose
//! only instruction is `ControlWait`, call `Runtime::step`, and then
//! inspect the thread's `status` and `yield_reason`. This is possible
//! because `Scheduler.threads` and `VmThread` fields are `pub`.

use oxiwarp_vm::compiler::instruction::{CompiledValue, Instruction};
use oxiwarp_vm::runtime::runtime::Runtime;
use oxiwarp_vm::runtime::thread::{ThreadStatus, VmThread};
use oxiwarp_vm::runtime::yield_type::YieldReason;

/// Build a fresh `Runtime` with one entity, and push a single-thread that
/// runs the given instructions. Returns the runtime (the thread lives at
/// index 0 of `runtime.scheduler.threads`).
fn runtime_with_thread(instructions: Vec<Instruction>) -> Runtime {
    let mut runtime = Runtime::new();
    let entity_id = runtime.world.create_entity();
    let thread = VmThread::new(1, entity_id, "block_0".to_string(), instructions);
    runtime.scheduler.threads.push(thread);
    runtime
}

#[test]
fn control_wait_zero_duration_yields() {
    // duration = 0 -> dur_ms = max(0, 0) = 0 -> end_time = current_time.
    // The thread must still yield (status = Yielded, reason = Waiting).
    let instructions = vec![Instruction::ControlWait {
        duration: CompiledValue::Constant(oxiwarp_vm::Value::Number(0.0)),
    }];
    let mut runtime = runtime_with_thread(instructions);

    let has_threads = runtime.step();
    assert!(has_threads, "runtime should still have active threads after step");

    let thread = &runtime.scheduler.threads[0];
    assert_eq!(
        thread.status,
        ThreadStatus::Yielded,
        "ControlWait must yield the thread even for duration 0"
    );
    match &thread.yield_reason {
        YieldReason::Waiting(end_time) => {
            // end_time should be current_time + 0 = current_time.
            assert!(
                end_time.is_finite(),
                "Waiting end_time must be finite, got {}",
                end_time
            );
        }
        other => panic!(
            "expected YieldReason::Waiting after ControlWait, got {:?}",
            other
        ),
    }
}

#[test]
fn control_wait_positive_duration_yields_with_future_end_time() {
    // duration = 1.5 -> dur_ms = 1500 -> end_time = current_time + 1500.
    let instructions = vec![Instruction::ControlWait {
        duration: CompiledValue::Constant(oxiwarp_vm::Value::Number(1.5)),
    }];
    let mut runtime = runtime_with_thread(instructions);

    let before = runtime.current_time;
    let has_threads = runtime.step();
    assert!(has_threads);

    let thread = &runtime.scheduler.threads[0];
    assert_eq!(thread.status, ThreadStatus::Yielded);
    match &thread.yield_reason {
        YieldReason::Waiting(end_time) => {
            // end_time should be roughly current_time + 1500.
            assert!(
                *end_time >= before,
                "end_time ({}) should be >= current_time before step ({})",
                end_time,
                before
            );
            // Allow generous slack for slow CI; just verify it's in the future-ish.
            assert!(
                *end_time - before >= 1000.0,
                "end_time ({}) - before ({}) should be >= 1000 (1.5s wait)",
                end_time,
                before
            );
        }
        other => panic!("expected YieldReason::Waiting, got {:?}", other),
    }
}

#[test]
fn control_wait_negative_duration_clamped_to_zero_and_yields() {
    // duration = -1 -> dur_ms = max(0, -1000) = 0 -> end_time = current_time.
    // Must still yield at least once.
    let instructions = vec![Instruction::ControlWait {
        duration: CompiledValue::Constant(oxiwarp_vm::Value::Number(-1.0)),
    }];
    let mut runtime = runtime_with_thread(instructions);

    let has_threads = runtime.step();
    assert!(has_threads);

    let thread = &runtime.scheduler.threads[0];
    assert_eq!(
        thread.status,
        ThreadStatus::Yielded,
        "ControlWait with negative duration must still yield (clamped to 0)"
    );
    match &thread.yield_reason {
        YieldReason::Waiting(end_time) => {
            assert!(
                end_time.is_finite(),
                "Negative-duration wait must still produce a finite end_time"
            );
        }
        other => panic!("expected YieldReason::Waiting, got {:?}", other),
    }
}

#[test]
fn control_wait_advances_ip_before_yielding() {
    // ControlWait increments frame.ip BEFORE yielding, so the wait
    // instruction is not re-executed when the thread resumes.
    let instructions = vec![Instruction::ControlWait {
        duration: CompiledValue::Constant(oxiwarp_vm::Value::Number(0.0)),
    }];
    let mut runtime = runtime_with_thread(instructions);

    runtime.step();

    let thread = &runtime.scheduler.threads[0];
    let frame = thread
        .current_frame()
        .expect("thread should have a current frame");
    assert_eq!(
        frame.ip, 1,
        "frame.ip should be advanced past the ControlWait instruction"
    );
}

#[test]
fn control_wait_thread_resumes_after_end_time() {
    // For duration 0, end_time == current_time. On the very next step,
    // current_time will be >= end_time (time has moved forward), so the
    // thread should resume, find no more instructions, and become Done.
    // `step()` calls `remove_done_threads()` at the end, so a resumed-and-
    // completed thread is removed from the scheduler; we verify this by
    // checking that the thread vector becomes empty and `step()` returns
    // false (no active threads).
    let instructions = vec![Instruction::ControlWait {
        duration: CompiledValue::Constant(oxiwarp_vm::Value::Number(0.0)),
    }];
    let mut runtime = runtime_with_thread(instructions);

    // First step: yields.
    let has_threads = runtime.step();
    assert!(has_threads, "thread should be active after first step");
    assert_eq!(
        runtime.scheduler.threads[0].status,
        ThreadStatus::Yielded,
        "thread should be Yielded after the first ControlWait step"
    );

    // Second step: end_time has passed (current_time >= end_time), so the
    // thread resumes, finds no more instructions, becomes Done, and is
    // removed by remove_done_threads().
    let has_threads = runtime.step();
    assert!(
        !has_threads,
        "step() should report no active threads after the wait completed"
    );
    assert!(
        runtime.scheduler.threads.is_empty(),
        "done threads should be removed from the scheduler"
    );
}
