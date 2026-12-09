//! Time helpers for the runtime.
//!
//! On `wasm32` (the production target) we delegate to `js_sys::Date::now()`
//! as before. On non-wasm targets (used by `cargo test`), `js_sys::Date`
//! is a wasm-bindgen stub that panics at runtime, so we fall back to
//! `std::time::SystemTime` to obtain a monotonic-ish epoch millisecond
//! value. This is what allows the E2E parity tests under `tests/` to drive
//! the runtime via `Runtime::step()` natively.

/// Return the current time in milliseconds since the Unix epoch.
pub fn time_ms() -> f64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        native_time_ms()
    }
}

/// Return the current time in seconds since the Unix epoch.
pub fn time_secs() -> f64 {
    time_ms() / 1000.0
}

/// Return the current time in nanoseconds since the Unix epoch.
pub fn time_nanos() -> u64 {
    let ms = time_ms();
    (ms * 1_000_000.0) as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn native_time_ms() -> f64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0)
}
