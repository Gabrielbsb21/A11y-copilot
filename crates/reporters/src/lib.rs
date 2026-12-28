//! Report formatters (Terminal, JSON) for A11y Copilot findings.
//!
//! Reporters consume only canonical [`a11y_core::ScanReport`] types and remain
//! completely decoupled from external accessibility engine schemas (ADR 0001).

mod json;
mod terminal;

use std::fmt;

use a11y_core::ScanReport;
use thiserror::Error;

pub use a11y_core::domain_version;
pub use json::{JSON_REPORT_SCHEMA_VERSION, JsonReporter};
pub use terminal::TerminalReporter;

/// Errors that can occur while rendering a [`ScanReport`].
#[derive(Debug, Error)]
pub enum ReportError {
    /// Failed to serialize report to JSON.
    #[error("failed to serialize JSON report: {0}")]
    Serialization(#[from] serde_json::Error),

    /// Failed to format report string.
    #[error("failed to format report output: {0}")]
    Formatting(#[from] fmt::Error),
}

/// Formats a normalized [`ScanReport`] into a string representation.
pub trait ReportFormatter: fmt::Debug {
    /// Renders `report` into its target output representation.
    ///
    /// # Errors
    /// Returns [`ReportError`] if formatting or serialization fails.
    fn format(&self, report: &ScanReport) -> Result<String, ReportError>;
}
