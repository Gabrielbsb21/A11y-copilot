use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use a11y_core::{DomainError, Finding, ScanTarget};
use async_trait::async_trait;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq)]
pub struct EngineScanOutput {
    pub engine_name: String,
    pub page_title: Option<String>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("at least one accessibility engine must be configured")]
    NoEnginesConfigured,

    #[error(
        "accessibility runner script not found at `{0}` (set --runner-path or A11Y_RUNNER_PATH)"
    )]
    RunnerNotFound(PathBuf),

    #[error("failed to spawn engine process `{command}`: {source}")]
    SpawnFailed {
        command: String,
        #[source]
        source: std::io::Error,
    },

    #[error("engine subprocess I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("accessibility engine timed out after {0:?}")]
    Timeout(Duration),

    #[error("engine process failed (exit code: {exit_code:?}): {stderr}")]
    ProcessFailed {
        exit_code: Option<i32>,
        stderr: String,
    },

    #[error("engine returned invalid output: {message} (stderr: {stderr})")]
    InvalidOutput { message: String, stderr: String },

    #[error("unsupported runner contract version `{received}` (expected `{expected}`)")]
    UnsupportedContractVersion {
        expected: &'static str,
        received: String,
    },

    #[error("engine reported error `{code}`: {message}")]
    RunnerReportedError { code: String, message: String },

    #[error("domain invariant violated while normalizing findings: {0}")]
    Domain(#[from] DomainError),
}

#[async_trait]
pub trait AccessibilityEngine: Send + Sync + fmt::Debug {
    fn name(&self) -> &'static str;

    async fn analyze(&self, target: &ScanTarget) -> Result<EngineScanOutput, EngineError>;
}
