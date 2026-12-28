//! Structured JSON report formatter.

use a11y_core::{Finding, ScanReport, SeveritySummary};
use serde::Serialize;

use crate::{ReportError, ReportFormatter};

/// Schema version emitted by [`JsonReporter`].
pub const JSON_REPORT_SCHEMA_VERSION: &str = "1.0";

/// Formats [`ScanReport`] values as pretty-printed, schema-versioned JSON.
#[derive(Debug, Default, Clone, Copy)]
pub struct JsonReporter;

impl JsonReporter {
    /// Creates a new [`JsonReporter`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[derive(Debug, Serialize)]
struct JsonReportEnvelope<'a> {
    schema_version: &'static str,
    target: &'a str,
    page_title: Option<&'a str>,
    summary: SeveritySummary,
    findings: &'a [Finding],
}

impl ReportFormatter for JsonReporter {
    fn format(&self, report: &ScanReport) -> Result<String, ReportError> {
        let envelope = JsonReportEnvelope {
            schema_version: JSON_REPORT_SCHEMA_VERSION,
            target: report.target.as_str(),
            page_title: report.page_title.as_deref(),
            summary: report.summary(),
            findings: &report.findings,
        };

        Ok(serde_json::to_string_pretty(&envelope)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use a11y_core::{Category, ElementContext, Evidence, ScanTarget, Severity};

    #[test]
    fn formats_valid_json_envelope_with_summary_and_findings()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = ScanTarget::new("https://example.com")?;
        let finding = Finding::new(
            "axe:button-name:1",
            Category::MissingAccessibleName,
            Severity::Serious,
            "Buttons must have discernible text",
            "Ensure buttons have discernible text",
            ElementContext {
                selector: "#like-btn".to_owned(),
                html_snippet: "<button id=\"like-btn\"></button>".to_owned(),
                role: None,
                accessible_name: None,
                nearby_text: None,
            },
            vec![Evidence {
                engine: "axe-core".to_owned(),
                rule_id: "button-name".to_owned(),
                summary: "Element does not have inner text".to_owned(),
            }],
        )?;

        let report = ScanReport::new(target, Some("Community".to_owned()), vec![finding]);
        let rendered = JsonReporter::new().format(&report)?;
        let parsed: serde_json::Value = serde_json::from_str(&rendered)?;

        assert_eq!(parsed["schema_version"], "1.0");
        assert_eq!(parsed["target"], "https://example.com");
        assert_eq!(parsed["page_title"], "Community");
        assert_eq!(parsed["summary"]["total"], 1);
        assert_eq!(parsed["summary"]["serious"], 1);
        assert_eq!(parsed["findings"][0]["id"], "axe:button-name:1");
        assert_eq!(parsed["findings"][0]["category"], "missing_accessible_name");
        assert_eq!(parsed["findings"][0]["evidence"][0]["engine"], "axe-core");
        assert!(parsed["findings"][0]["interpretation"].is_null());

        Ok(())
    }
}
