//! Human-readable terminal report formatter.

use std::fmt::Write as _;

use a11y_core::{Category, Finding, ScanReport, Severity};

use crate::{ReportError, ReportFormatter};

/// Formats [`ScanReport`] values for terminal output, visually separating
/// deterministic [`a11y_core::Evidence`] from probabilistic [`a11y_core::AiInterpretation`] (ADR 0002).
#[derive(Debug, Default, Clone, Copy)]
pub struct TerminalReporter;

impl TerminalReporter {
    /// Creates a new [`TerminalReporter`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl ReportFormatter for TerminalReporter {
    fn format(&self, report: &ScanReport) -> Result<String, ReportError> {
        let mut out = String::new();
        let summary = report.summary();

        writeln!(out, "A11y Copilot")?;
        writeln!(out)?;
        writeln!(out, "Target:")?;
        writeln!(out, "{}", report.target.as_str())?;

        if let Some(title) = &report.page_title {
            writeln!(out)?;
            writeln!(out, "Page title:")?;
            writeln!(out, "{title}")?;
        }

        writeln!(out)?;
        writeln!(out, "Findings: {}", summary.total)?;
        writeln!(out, "  Critical: {}", summary.critical)?;
        writeln!(out, "  Serious:  {}", summary.serious)?;
        writeln!(out, "  Moderate: {}", summary.moderate)?;
        writeln!(out, "  Minor:    {}", summary.minor)?;

        if report.findings.is_empty() {
            writeln!(out)?;
            writeln!(out, "No accessibility findings detected.")?;
            writeln!(
                out,
                "Note: automated checks cannot guarantee full WCAG conformance; manual review is still required."
            )?;
            return Ok(out);
        }

        for (index, finding) in report.findings.iter().enumerate() {
            writeln!(out)?;
            write_finding(&mut out, index + 1, finding)?;
        }

        Ok(out)
    }
}

fn write_finding(out: &mut String, position: usize, finding: &Finding) -> Result<(), ReportError> {
    writeln!(
        out,
        "{position}. [{}] {} ({})",
        severity_label(finding.severity),
        finding.title,
        category_label(&finding.category),
    )?;
    writeln!(out, "   ID: {}", finding.id)?;
    writeln!(out, "   Selector: {}", finding.element.selector)?;
    if !finding.element.html_snippet.trim().is_empty() {
        writeln!(
            out,
            "   HTML: {}",
            single_line(&finding.element.html_snippet)
        )?;
    }
    writeln!(out, "   Impact: {}", finding.user_impact)?;

    writeln!(out, "   Deterministic evidence:")?;
    for item in &finding.evidence {
        writeln!(
            out,
            "     - [{} / {}] {}",
            item.engine,
            item.rule_id,
            single_line(&item.summary)
        )?;
    }

    if let Some(ai) = &finding.interpretation {
        let review_label = if ai.requires_human_review {
            "yes"
        } else {
            "no"
        };
        writeln!(
            out,
            "   AI interpretation (confidence: {:.0}%, human review required: {review_label}):",
            ai.confidence.value() * 100.0
        )?;
        writeln!(out, "     Possible intent: {}", ai.possible_intent)?;
        writeln!(out, "     Explanation: {}", ai.explanation)?;
        writeln!(out, "     Suggested fix: {}", ai.suggested_fix)?;
    }

    Ok(())
}

const fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Critical => "CRITICAL",
        Severity::Serious => "SERIOUS",
        Severity::Moderate => "MODERATE",
        Severity::Minor => "MINOR",
    }
}

fn category_label(category: &Category) -> &str {
    match category {
        Category::MissingAccessibleName => "missing_accessible_name",
        Category::MissingTextAlternative => "missing_text_alternative",
        Category::MissingFormLabel => "missing_form_label",
        Category::HeadingOrder => "heading_order",
        Category::InteractiveSemantics => "interactive_semantics",
        Category::ColorContrast => "color_contrast",
        Category::Other(rule_id) => rule_id.as_str(),
    }
}

fn single_line(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use a11y_core::{AiInterpretation, Confidence, ElementContext, Evidence, ScanTarget};

    #[test]
    fn renders_empty_report_with_manual_review_note() -> Result<(), Box<dyn std::error::Error>> {
        let target = ScanTarget::new("https://example.com")?;
        let report = ScanReport::new(target, Some("Clean Page".to_owned()), Vec::new());

        let output = TerminalReporter::new().format(&report)?;
        assert!(output.contains("A11y Copilot"));
        assert!(output.contains("https://example.com"));
        assert!(output.contains("Clean Page"));
        assert!(output.contains("Findings: 0"));
        assert!(output.contains("No accessibility findings detected."));
        assert!(output.contains("manual review is still required"));

        Ok(())
    }

    #[test]
    fn renders_findings_separating_deterministic_evidence_and_ai_interpretation()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = ScanTarget::new("file:///fixtures/ambiguous-buttons.html")?;
        let finding = Finding::new(
            "axe:button-name:1",
            Category::MissingAccessibleName,
            Severity::Critical,
            "Buttons must have discernible text",
            "Screen reader users cannot determine the button action.",
            ElementContext {
                selector: "#fav-btn".to_owned(),
                html_snippet: "<button id=\"fav-btn\"><svg aria-hidden=\"true\"></svg></button>"
                    .to_owned(),
                role: None,
                accessible_name: None,
                nearby_text: None,
            },
            vec![Evidence {
                engine: "axe-core".to_owned(),
                rule_id: "button-name".to_owned(),
                summary: "Element does not have inner text".to_owned(),
            }],
        )?
        .with_interpretation(AiInterpretation {
            possible_intent: "Adicionar aos favoritos".to_owned(),
            explanation: "Located inside a product card.".to_owned(),
            suggested_fix: "<button id=\"fav-btn\" aria-label=\"Adicionar aos favoritos\">"
                .to_owned(),
            confidence: Confidence::new(0.82)?,
            requires_human_review: true,
        });

        let report = ScanReport::new(target, Some("Vitrine".to_owned()), vec![finding]);
        let output = TerminalReporter::new().format(&report)?;

        assert!(output.contains("Findings: 1"));
        assert!(output.contains("Critical: 1"));
        assert!(output.contains(
            "1. [CRITICAL] Buttons must have discernible text (missing_accessible_name)"
        ));
        assert!(output.contains("Selector: #fav-btn"));
        assert!(output.contains("Deterministic evidence:"));
        assert!(output.contains("[axe-core / button-name] Element does not have inner text"));
        assert!(
            output.contains("AI interpretation (confidence: 82%, human review required: yes):")
        );
        assert!(output.contains("Possible intent: Adicionar aos favoritos"));

        Ok(())
    }
}
