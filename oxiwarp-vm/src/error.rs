use std::fmt;

#[derive(Debug, Clone)]
pub enum VmError {
    ProjectLoadError(String),
    BlockExecutionError { opcode: String, reason: String },
    StackOverflow { depth: u32 },
    CloneLimitExceeded { current: u32, limit: u32 },
    InvalidInstruction { index: usize },
    InvalidValue { expected: &'static str, got: String },
    IoError(String),
    SerializationError(String),
    RuntimeError(String),
    EntityNotFound,
    ComponentNotFound,
    ThreadNotFound,
}

impl fmt::Display for VmError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VmError::ProjectLoadError(msg) => write!(f, "项目加载失败: {}", msg),
            VmError::BlockExecutionError { opcode, reason } => {
                write!(f, "积木执行错误 [{}]: {}", opcode, reason)
            }
            VmError::StackOverflow { depth } => {
                write!(f, "调用栈溢出，深度: {}", depth)
            }
            VmError::CloneLimitExceeded { current, limit } => {
                write!(f, "克隆体数量超限: {}/{}", current, limit)
            }
            VmError::InvalidInstruction { index } => {
                write!(f, "无效指令，索引: {}", index)
            }
            VmError::InvalidValue { expected, got } => {
                write!(f, "无效值: 期望 {}, 实际 {}", expected, got)
            }
            VmError::IoError(msg) => write!(f, "IO错误: {}", msg),
            VmError::SerializationError(msg) => write!(f, "序列化错误: {}", msg),
            VmError::RuntimeError(msg) => write!(f, "运行时错误: {}", msg),
            VmError::EntityNotFound => write!(f, "实体未找到"),
            VmError::ComponentNotFound => write!(f, "组件未找到"),
            VmError::ThreadNotFound => write!(f, "线程未找到"),
        }
    }
}

impl std::error::Error for VmError {}

pub type VmResult<T> = Result<T, VmError>;
