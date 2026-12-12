use std::fmt;

#[derive(Debug)]
pub enum CpuError {
    UnsupportedOperation(String),
    InvalidState(String),
}

impl fmt::Display for CpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CpuError::UnsupportedOperation(message) => {
                write!(f, "Unsupported CPU operation: {message}")
            }
            CpuError::InvalidState(message) => {
                write!(f, "Invalid CPU state: {message}")
            }
        }
    }
}

impl std::error::Error for CpuError {}
