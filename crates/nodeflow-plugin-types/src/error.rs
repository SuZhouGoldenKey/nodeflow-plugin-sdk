use std::result;

#[derive(Debug, thiserror::Error)]
pub enum FlowError {
    #[error("execution cancelled")]
    Cancelled,

    #[error("graph validation failed: {0}")]
    Validation(String),

    #[error("graph contains a cycle")]
    Cycle,

    #[error("unknown node kind: {0}")]
    UnknownNodeKind(String),

    #[error("node {node} failed: {message}")]
    Node { node: String, message: String },

    #[error("node {node} panicked: {message}")]
    Panic { node: String, message: String },

    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = result::Result<T, FlowError>;
