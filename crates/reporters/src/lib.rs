mod json;
mod terminal;

use std::fmt;

use a11y_core::ScanReport;
use thiserror::Error;

pub use a11y_core::domain_version;
pub use json::{JSON_REPORT_SCHEMA_VERSION, JsonReporter};
pub use terminal::TerminalReporter;

#[derive(Debug, Error)]
pub enum ReportError {
    #[error("failed to serialize JSON report: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("failed to format report output: {0}")]
    Formatting(#[from] fmt::Error),
}

pub trait ReportFormatter: fmt::Debug {
    fn format(&self, report: &ScanReport) -> Result<String, ReportError>;
}
