#[derive(Debug, Clone, PartialEq)]
pub enum YieldReason {
    None,
    NextFrame,
    NextTick,
    Waiting(f64),
    WaitingBroadcast,
    WaitingInput,
}

impl Default for YieldReason {
    fn default() -> Self {
        YieldReason::None
    }
}
