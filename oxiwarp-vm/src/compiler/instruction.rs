use crate::value::Value;

#[derive(Debug, Clone)]
pub enum CompiledValue {
    Constant(Value),
    Variable(String),
    ListContents(String),
    ListLength(String),
    ListItem { name: String, index: Box<CompiledValue> },
    ListContains { name: String, value: Box<CompiledValue> },
    Instruction(Box<Instruction>),
}

impl CompiledValue {
    pub fn const_num(n: f64) -> Self {
        CompiledValue::Constant(Value::Number(n))
    }

    pub fn const_str(s: &str) -> Self {
        CompiledValue::Constant(Value::String(s.to_string()))
    }

    pub fn const_bool(b: bool) -> Self {
        CompiledValue::Constant(Value::Bool(b))
    }
}

impl PartialEq for CompiledValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (CompiledValue::Constant(a), CompiledValue::Constant(b)) => a.scratch_equals(b),
            (CompiledValue::Variable(a), CompiledValue::Variable(b)) => a == b,
            (CompiledValue::ListContents(a), CompiledValue::ListContents(b)) => a == b,
            (CompiledValue::ListLength(a), CompiledValue::ListLength(b)) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RotationStyle {
    AllAround,
    LeftRight,
    DontRotate,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StopMode {
    All,
    ThisScript,
    OtherScriptsInSprite,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrontBack {
    Front,
    Back,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ForwardBackward {
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CurrentMenu {
    Year,
    Month,
    Date,
    DayOfWeek,
    Hour,
    Minute,
    Second,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MathOp {
    Abs,
    Floor,
    Ceiling,
    Sqrt,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Ln,
    Log,
    EPower,
    TenPower,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    Color,
    Fisheye,
    Whirl,
    Pixelate,
    Mosaic,
    Brightness,
    Ghost,
}

impl Effect {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "color" => Some(Effect::Color),
            "fisheye" => Some(Effect::Fisheye),
            "whirl" => Some(Effect::Whirl),
            "pixelate" => Some(Effect::Pixelate),
            "mosaic" => Some(Effect::Mosaic),
            "brightness" => Some(Effect::Brightness),
            "ghost" => Some(Effect::Ghost),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SoundEffect {
    Pitch,
    Pan,
}

impl SoundEffect {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "pitch" => Some(SoundEffect::Pitch),
            "pan" => Some(SoundEffect::Pan),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DragMode {
    Draggable,
    NotDraggable,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PenColorParam {
    Color,
    Saturation,
    Brightness,
    Transparency,
}

impl PenColorParam {
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "color" => Some(PenColorParam::Color),
            "saturation" => Some(PenColorParam::Saturation),
            "brightness" => Some(PenColorParam::Brightness),
            "transparency" => Some(PenColorParam::Transparency),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    MotionMoveSteps { steps: CompiledValue },
    MotionGoToXY { x: CompiledValue, y: CompiledValue },
    MotionGoTo { target: CompiledValue },
    MotionTurnRight { degrees: CompiledValue },
    MotionTurnLeft { degrees: CompiledValue },
    MotionPointInDirection { direction: CompiledValue },
    MotionPointTowards { target: CompiledValue },
    MotionGlide { secs: CompiledValue, x: CompiledValue, y: CompiledValue },
    MotionGlideTo { secs: CompiledValue, target: CompiledValue },
    MotionSetX { x: CompiledValue },
    MotionSetY { y: CompiledValue },
    MotionChangeX { dx: CompiledValue },
    MotionChangeY { dy: CompiledValue },
    MotionBounceOffEdge,
    MotionSetRotationStyle { style: RotationStyle },
    MotionXPosition,
    MotionYPosition,
    MotionDirection,

    LooksSay { message: CompiledValue },
    LooksSayForSecs { message: CompiledValue, secs: CompiledValue },
    LooksThink { message: CompiledValue },
    LooksThinkForSecs { message: CompiledValue, secs: CompiledValue },
    LooksSwitchCostumeTo { costume: CompiledValue },
    LooksNextCostume,
    LooksSwitchBackdropTo { backdrop: CompiledValue },
    LooksSwitchBackdropAndWait { backdrop: CompiledValue },
    LooksNextBackdrop,
    LooksChangeEffectBy { effect: Effect, change: CompiledValue },
    LooksSetEffectTo { effect: Effect, value: CompiledValue },
    LooksClearEffects,
    LooksShow,
    LooksHide,
    LooksChangeSizeBy { change: CompiledValue },
    LooksSetSizeTo { size: CompiledValue },
    LooksGotoFrontBack { where_: FrontBack },
    LooksGoForwardBackwardLayers { where_: ForwardBackward, layers: CompiledValue },
    LooksSize,
    LooksCostumeNumberName { number_name: String },
    LooksBackdropNumberName { number_name: String },

    SoundPlayUntilDone { sound: CompiledValue },
    SoundStartPlaying { sound: CompiledValue },
    SoundStopAllSounds,
    SoundChangeEffectBy { effect: SoundEffect, change: CompiledValue },
    SoundSetEffectTo { effect: SoundEffect, value: CompiledValue },
    SoundClearEffects,
    SoundChangeVolumeBy { volume: CompiledValue },
    SoundSetVolumeTo { volume: CompiledValue },
    SoundVolume,

    ControlWait { duration: CompiledValue },
    ControlRepeat { times: CompiledValue, body: Vec<Instruction> },
    ControlForever { body: Vec<Instruction> },
    ControlIf { condition: CompiledValue, body: Vec<Instruction> },
    ControlIfElse { condition: CompiledValue, if_body: Vec<Instruction>, else_body: Vec<Instruction> },
    ControlWaitUntil { condition: CompiledValue },
    ControlRepeatUntil { condition: CompiledValue, body: Vec<Instruction> },
    ControlRepeatWhile { condition: CompiledValue, body: Vec<Instruction> },
    ControlForEach { variable: String, value: CompiledValue, body: Vec<Instruction> },
    ControlStop { mode: StopMode },
    ControlCreateCloneOf { target: CompiledValue },
    ControlDeleteThisClone,
    ControlGetCounter,
    ControlIncrCounter,
    ControlClearCounter,
    ControlAllAtOnce { body: Vec<Instruction> },

    EventBroadcast { message: CompiledValue },
    EventBroadcastAndWait { message: CompiledValue },

    SensingTouchingObject { object: CompiledValue },
    SensingTouchingColor { color: CompiledValue },
    SensingColorIsTouchingColor { color: CompiledValue, target: CompiledValue },
    SensingDistanceTo { target: CompiledValue },
    SensingAskAndWait { question: CompiledValue },
    SensingAnswer,
    SensingKeyPressed { key: CompiledValue },
    SensingMouseDown,
    SensingMouseX,
    SensingMouseY,
    SensingLoudness,
    SensingLoud,
    SensingTimer,
    SensingResetTimer,
    SensingOf { property: String, target: CompiledValue },
    SensingSetDragMode { mode: DragMode },
    SensingXPositionOf { target: CompiledValue },
    SensingYPositionOf { target: CompiledValue },
    SensingDirectionOf { target: CompiledValue },
    SensingCostumeNumberOf { target: CompiledValue },
    SensingSizeOf { target: CompiledValue },
    SensingCurrent { menu: CurrentMenu },
    SensingDaysSince2000,
    SensingUsername,

    OperatorAdd { left: CompiledValue, right: CompiledValue },
    OperatorSubtract { left: CompiledValue, right: CompiledValue },
    OperatorMultiply { left: CompiledValue, right: CompiledValue },
    OperatorDivide { left: CompiledValue, right: CompiledValue },
    OperatorRandom { from: CompiledValue, to: CompiledValue },
    OperatorGreaterThan { left: CompiledValue, right: CompiledValue },
    OperatorLessThan { left: CompiledValue, right: CompiledValue },
    OperatorEquals { left: CompiledValue, right: CompiledValue },
    OperatorAnd { left: CompiledValue, right: CompiledValue },
    OperatorOr { left: CompiledValue, right: CompiledValue },
    OperatorNot { operand: CompiledValue },
    OperatorJoin { left: CompiledValue, right: CompiledValue },
    OperatorLetterOf { letter: CompiledValue, string: CompiledValue },
    OperatorLengthOfString { string: CompiledValue },
    OperatorContains { string: CompiledValue, contains: CompiledValue },
    OperatorModulo { left: CompiledValue, right: CompiledValue },
    OperatorRound { number: CompiledValue },
    OperatorMathOp { op: MathOp, number: CompiledValue },

    VariableSet { name: String, value: CompiledValue },
    VariableChange { name: String, value: CompiledValue },
    VariableShow { name: String },
    VariableHide { name: String },
    VariableGet { name: String },
    ListAppend { name: String, value: CompiledValue },
    ListDelete { name: String, index: CompiledValue },
    ListDeleteAll { name: String },
    ListInsertAt { name: String, index: CompiledValue, value: CompiledValue },
    ListReplaceAt { name: String, index: CompiledValue, value: CompiledValue },
    ListGetItem { name: String, index: CompiledValue },
    ListLength { name: String },
    ListContains { name: String, value: CompiledValue },
    ListItemNumOf { name: String, value: CompiledValue },
    ListShow { name: String },
    ListHide { name: String },

    PenClear,
    PenStamp,
    PenPenDown,
    PenPenUp,
    PenSetColor { color: CompiledValue },
    PenChangeColorBy { change: CompiledValue },
    PenSetSize { size: CompiledValue },
    PenChangeSizeBy { change: CompiledValue },
    PenChangeShadeBy { change: CompiledValue },
    PenSetShade { shade: CompiledValue },
    PenSetColorParamTo { param: PenColorParam, value: CompiledValue },
    PenChangeColorParamBy { param: PenColorParam, change: CompiledValue },
    PenSetPenHueToNumber { hue: CompiledValue },
    PenChangePenHueBy { change: CompiledValue },

    ProcedureCall { proc_code: String, args: Vec<CompiledValue>, warp: bool, body: Vec<Instruction> },
    ProcedureReturn,

    Yield,
    YieldTick,
    Nop,
}
