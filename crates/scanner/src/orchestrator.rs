//! Orchestration across one or more pluggable [`AccessibilityEngine`] implementations.

use a11y_core::{Finding, ScanReport, ScanTarget};
use tracing::{debug, info};

use crate::engine::{AccessibilityEngine, EngineError};

/// Executes configured [`AccessibilityEngine`] instances and assembles a deterministic [`ScanReport`].
#[derive(Debug)]
pub struct ScanOrchestrator {
    engines: Vec<Box<dyn AccessibilityEngine>>,
}

impl ScanOrchestrator {
    /// Creates a new [`ScanOrchestrator`] with one or more engines.
    ///
    /// # Errors
    /// Returns [`EngineError::NoEnginesConfigured`] if `engines` is empty.
    pub fn new(engines: Vec<Box<dyn AccessibilityEngine>>) -> Result<Self, EngineError> {
        if engines.is_empty() {
            return Err(EngineError::NoEnginesConfigured);
        }

        Ok(Self { engines })
    }

    /// Runs all registered engines against `target` and returns a deterministically ordered [`ScanReport`].
    ///
    /// # Errors
    /// Propagates any [`EngineError`] returned by a configured engine.
    pub async fn scan(&self, target: &ScanTarget) -> Result<ScanReport, EngineError> {
        info!(
            target = target.as_str(),
            engine_count = self.engines.len(),
            "starting accessibility scan"
        );

        let mut page_title: Option<String> = None;
        let mut findings: Vec<Finding> = Vec::new();

        for engine in &self.engines {
            debug!(
                engine = engine.name(),
                target = target.as_str(),
                "running engine"
            );
            let output = engine.analyze(target).await?;

            if page_title.is_none() {
                page_title = output.page_title.filter(|title| !title.trim().is_empty());
            }

            findings.extend(output.findings);
        }

        sort_findings_deterministically(&mut findings);

        info!(
            target = target.as_str(),
            findings_count = findings.len(),
            "completed accessibility scan"
        );

        Ok(ScanReport::new(target.clone(), page_title, findings))
    }
}

fn sort_findings_deterministically(findings: &mut [Finding]) {
    findings.sort_by(|left, right| {
        right
            .severity
            .cmp(&left.severity)
            .then_with(|| left.element.selector.cmp(&right.element.selector))
            .then_with(|| left.id.cmp(&right.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::EngineScanOutput;
    use a11y_core::{Category, ElementContext, Evidence, Severity};
    use async_trait::async_trait;

    #[derive(Debug)]
    struct StubEngine {
        name: &'static str,
        page_title: Option<String>,
        findings: Vec<Finding>,
    }

    #[async_trait]
    impl AccessibilityEngine for StubEngine {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn analyze(&self, _target: &ScanTarget) -> Result<EngineScanOutput, EngineError> {
            Ok(EngineScanOutput {
                engine_name: self.name.to_owned(),
                page_title: self.page_title.clone(),
                findings: self.findings.clone(),
            })
        }
    }

    fn make_finding(id: &str, selector: &str, severity: Severity) -> Result<Finding, EngineError> {
        let finding = Finding::new(
            id,
            Category::MissingAccessibleName,
            severity,
            "Missing accessible name",
            "Screen reader users cannot determine the control action.",
            ElementContext {
                selector: selector.to_owned(),
                html_snippet: format!("<button id=\"{selector}\"></button>"),
                role: None,
                accessible_name: None,
                nearby_text: None,
            },
            vec![Evidence {
                engine: "stub".to_owned(),
                rule_id: "button-name".to_owned(),
                summary: "Button has no discernible text".to_owned(),
            }],
        )?;
        Ok(finding)
    }

    #[test]
    fn orchestrator_rejects_empty_engine_list() {
        let result = ScanOrchestrator::new(Vec::new());
        assert!(matches!(result, Err(EngineError::NoEnginesConfigured)));
    }

    #[tokio::test]
    async fn orchestrator_aggregates_and_sorts_findings_deterministically()
    -> Result<(), EngineError> {
        let target = ScanTarget::new("https://example.com")?;

        let engine_a = StubEngine {
            name: "engine-a",
            page_title: Some("Example Page".to_owned()),
            findings: vec![
                make_finding("f-minor", "#z-btn", Severity::Minor)?,
                make_finding("f-crit-b", "#b-btn", Severity::Critical)?,
            ],
        };
        let engine_b = StubEngine {
            name: "engine-b",
            page_title: Some("Ignored Title".to_owned()),
            findings: vec![
                make_finding("f-serious", "#a-btn", Severity::Serious)?,
                make_finding("f-crit-a", "#a-btn", Severity::Critical)?,
            ],
        };

        let orchestrator = ScanOrchestrator::new(vec![Box::new(engine_a), Box::new(engine_b)])?;
        let report = orchestrator.scan(&target).await?;

        assert_eq!(report.page_title.as_deref(), Some("Example Page"));
        let ids: Vec<&str> = report.findings.iter().map(|f| f.id.as_str()).collect();
        assert_eq!(ids, vec!["f-crit-a", "f-crit-b", "f-serious", "f-minor"]);

        Ok(())
    }
}
