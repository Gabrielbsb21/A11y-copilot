//! Engine-agnostic traits, outputs, and errors for accessibility scanning.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use a11y_core::{DomainError, Finding, ScanTarget};
use async_trait::async_trait;
use thiserror::Error;

/// Normalized result produced by a single [`AccessibilityEngine`] execution.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineScanOutput {
    /// Name of the engine that produced this output (e.g., `"axe-core"`).
    pub engine_name: String,
    /// Document `<title>` captured from the scanned page, if available.
    pub page_title: Option<String>,
    /// Deterministic findings normalized into the A11y Copilot domain.
    pub findings: Vec<Finding>,
}

/// Errors produced while locating, invoking, or normalizing an accessibility engine.
#[derive(Debug, Error)]
pub enum EngineError {
    /// Attempted to construct a [`crate::ScanOrchestrator`] without any engines.
    #[error("at least one accessibility engine must be configured")]
    NoEnginesConfigured,

    /// The external runner entrypoint could not be found on disk.
    #[error(
        "accessibility runner script not found at `{0}` (set --runner-path or A11Y_RUNNER_PATH)"
    )]
    RunnerNotFound(PathBuf),

    /// Failed to spawn the external engine process.
    #[error("failed to spawn engine process `{command}`: {source}")]
    SpawnFailed {
        /// Binary or command attempted.
        command: String,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },

    /// I/O error while communicating with an engine subprocess.
    #[error("engine subprocess I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// Engine execution exceeded its configured timeout.
    #[error("accessibility engine timed out after {0:?}")]
    Timeout(Duration),

    /// Engine process exited with a non-zero status without a structured error response.
    #[error("engine process failed (exit code: {exit_code:?}): {stderr}")]
    ProcessFailed {
        /// Exit code returned by the subprocess, if available.
        exit_code: Option<i32>,
        /// Captured diagnostic output from `stderr`.
        stderr: String,
    },

    /// Engine process produced invalid or unexpected output on `stdout`.
    #[error("engine returned invalid output: {message} (stderr: {stderr})")]
    InvalidOutput {
        /// Parse or schema validation detail.
        message: String,
        /// Captured diagnostic output from `stderr`.
        stderr: String,
    },

    /// Engine process returned an unsupported contract version.
    #[error("unsupported runner contract version `{received}` (expected `{expected}`)")]
    UnsupportedContractVersion {
        /// Version expected by this adapter.
        expected: &'static str,
        /// Version reported by the runner.
        received: String,
    },

    /// Engine process returned a structured error payload according to the contract.
    #[error("engine reported error `{code}`: {message}")]
    RunnerReportedError {
        /// Machine-readable error code from the runner.
        code: String,
        /// Human-readable diagnostic message from the runner.
        message: String,
    },

    /// A domain invariant failed while normalizing findings.
    #[error("domain invariant violated while normalizing findings: {0}")]
    Domain(#[from] DomainError),
}

/// Pluggable accessibility analysis engine (ADR 0001).
#[async_trait]
pub trait AccessibilityEngine: Send + Sync + fmt::Debug {
    /// Short identifier for this engine (e.g., `"axe-core"`, `"native"`).
    fn name(&self) -> &'static str;

    /// Analyzes the validated [`ScanTarget`] and returns normalized domain findings.
    ///
    /// # Errors
    /// Returns an [`EngineError`] if the underlying tool fails, times out, violates the
    /// contract, or produces invalid findings.
    async fn analyze(&self, target: &ScanTarget) -> Result<EngineScanOutput, EngineError>;
}
