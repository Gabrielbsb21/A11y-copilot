use serde::{Deserialize, Serialize};
use thiserror::Error;

#[must_use]
pub const fn domain_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[derive(Debug, Clone, PartialEq, Error)]
pub enum DomainError {
    #[error("scan target URL cannot be empty")]
    EmptyTargetUrl,

    #[error("unsupported or malformed target URL `{0}` (expected http://, https://, or file://)")]
    UnsupportedUrlScheme(String),

    #[error("confidence score `{0}` must be a finite number between 0.0 and 1.0")]
    InvalidConfidenceScore(f32),

    #[error("finding `{0}` must contain at least one deterministic evidence record")]
    MissingDeterministicEvidence(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanTarget {
    url: String,
}

impl ScanTarget {
    pub fn new(raw_url: impl Into<String>) -> Result<Self, DomainError> {
        let trimmed = raw_url.into().trim().to_owned();
        if trimmed.is_empty() {
            return Err(DomainError::EmptyTargetUrl);
        }

        let remainder = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .or_else(|| trimmed.strip_prefix("file://"));

        match remainder {
            Some(rest) if !rest.trim().is_empty() => Ok(Self { url: trimmed }),
            _ => Err(DomainError::UnsupportedUrlScheme(trimmed)),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.url
    }
}

impl TryFrom<&str> for ScanTarget {
    type Error = DomainError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<String> for ScanTarget {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Minor,
    Moderate,
    Serious,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    MissingAccessibleName,
    MissingTextAlternative,
    MissingFormLabel,
    HeadingOrder,
    InteractiveSemantics,
    ColorContrast,
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub engine: String,
    pub rule_id: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementContext {
    pub selector: String,
    pub html_snippet: String,
    pub role: Option<String>,
    pub accessible_name: Option<String>,
    pub nearby_text: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct Confidence(f32);

impl Confidence {
    pub fn new(score: f32) -> Result<Self, DomainError> {
        if score.is_finite() && (0.0..=1.0).contains(&score) {
            Ok(Self(score))
        } else {
            Err(DomainError::InvalidConfidenceScore(score))
        }
    }

    #[must_use]
    pub const fn value(self) -> f32 {
        self.0
    }
}

impl TryFrom<f32> for Confidence {
    type Error = DomainError;

    fn try_from(value: f32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Confidence> for f32 {
    fn from(confidence: Confidence) -> Self {
        confidence.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AiInterpretation {
    pub possible_intent: String,
    pub explanation: String,
    pub suggested_fix: String,
    pub confidence: Confidence,
    pub requires_human_review: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub id: String,
    pub category: Category,
    pub severity: Severity,
    pub title: String,
    pub user_impact: String,
    pub element: ElementContext,
    pub evidence: Vec<Evidence>,
    pub interpretation: Option<AiInterpretation>,
}

impl Finding {
    pub fn new(
        id: impl Into<String>,
        category: Category,
        severity: Severity,
        title: impl Into<String>,
        user_impact: impl Into<String>,
        element: ElementContext,
        evidence: Vec<Evidence>,
    ) -> Result<Self, DomainError> {
        let id = id.into();
        if evidence.is_empty() {
            return Err(DomainError::MissingDeterministicEvidence(id));
        }

        Ok(Self {
            id,
            category,
            severity,
            title: title.into(),
            user_impact: user_impact.into(),
            element,
            evidence,
            interpretation: None,
        })
    }

    #[must_use]
    pub fn with_interpretation(mut self, interpretation: AiInterpretation) -> Self {
        self.interpretation = Some(interpretation);
        self
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeveritySummary {
    pub total: usize,
    pub critical: usize,
    pub serious: usize,
    pub moderate: usize,
    pub minor: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScanReport {
    pub target: ScanTarget,
    pub page_title: Option<String>,
    pub findings: Vec<Finding>,
}

impl ScanReport {
    #[must_use]
    pub const fn new(
        target: ScanTarget,
        page_title: Option<String>,
        findings: Vec<Finding>,
    ) -> Self {
        Self {
            target,
            page_title,
            findings,
        }
    }

    #[must_use]
    pub fn summary(&self) -> SeveritySummary {
        let mut summary = SeveritySummary {
            total: self.findings.len(),
            ..SeveritySummary::default()
        };

        for finding in &self.findings {
            match finding.severity {
                Severity::Critical => summary.critical += 1,
                Severity::Serious => summary.serious += 1,
                Severity::Moderate => summary.moderate += 1,
                Severity::Minor => summary.minor += 1,
            }
        }

        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_evidence() -> Evidence {
        Evidence {
            engine: "axe-core".to_owned(),
            rule_id: "button-name".to_owned(),
            summary: "Element does not have inner text that is visible to screen readers"
                .to_owned(),
        }
    }

    fn sample_element() -> ElementContext {
        ElementContext {
            selector: "#fav-btn".to_owned(),
            html_snippet: "<button id=\"fav-btn\"><svg aria-hidden=\"true\"></svg></button>"
                .to_owned(),
            role: Some("button".to_owned()),
            accessible_name: None,
            nearby_text: Some("Fone Bluetooth Cancelamento de Ruído R$ 599,00".to_owned()),
        }
    }

    #[test]
    fn domain_version_is_not_empty() {
        assert_ne!(domain_version(), "");
    }

    #[test]
    fn scan_target_accepts_http_https_and_file_urls() {
        for valid in [
            "http://localhost:3000",
            "https://example.com/app",
            "file:///Users/dev/fixtures/ambiguous-buttons.html",
        ] {
            let target = ScanTarget::try_from(valid);
            assert!(target.is_ok(), "expected `{valid}` to be valid");
            assert_eq!(target.as_ref().map(ScanTarget::as_str), Ok(valid));
        }
    }

    #[test]
    fn scan_target_rejects_empty_or_unsupported_schemes() {
        assert_eq!(ScanTarget::new("   "), Err(DomainError::EmptyTargetUrl));
        assert_eq!(
            ScanTarget::new("ftp://example.com"),
            Err(DomainError::UnsupportedUrlScheme(
                "ftp://example.com".to_owned()
            ))
        );
        assert_eq!(
            ScanTarget::new("https://"),
            Err(DomainError::UnsupportedUrlScheme("https://".to_owned()))
        );
    }

    #[test]
    fn confidence_enforces_unit_interval() {
        assert!(Confidence::new(0.0).is_ok());
        assert!(Confidence::new(0.78).is_ok());
        assert!(Confidence::new(1.0).is_ok());

        assert_eq!(
            Confidence::new(-0.01),
            Err(DomainError::InvalidConfidenceScore(-0.01))
        );
        assert_eq!(
            Confidence::new(1.01),
            Err(DomainError::InvalidConfidenceScore(1.01))
        );
        assert!(matches!(
            Confidence::new(f32::NAN),
            Err(DomainError::InvalidConfidenceScore(_))
        ));
    }

    #[test]
    fn confidence_rejects_out_of_bounds_during_json_deserialization() {
        let valid_json = "0.85";
        let parsed: Result<Confidence, _> = serde_json::from_str(valid_json);
        assert!(parsed.is_ok());

        let invalid_json = "1.45";
        let rejected: Result<Confidence, _> = serde_json::from_str(invalid_json);
        assert!(rejected.is_err());
    }

    #[test]
    fn finding_requires_at_least_one_deterministic_evidence() {
        let result = Finding::new(
            "finding-1",
            Category::MissingAccessibleName,
            Severity::Serious,
            "O botão não possui nome acessível",
            "Pessoas usando leitor de tela não conseguem identificar a ação do botão.",
            sample_element(),
            vec![],
        );

        assert_eq!(
            result,
            Err(DomainError::MissingDeterministicEvidence(
                "finding-1".to_owned()
            ))
        );
    }

    #[test]
    fn report_summary_aggregates_severities_and_serializes_cleanly() -> Result<(), DomainError> {
        let target = ScanTarget::new("http://localhost:3000")?;
        let confidence = Confidence::new(0.78)?;

        let finding = Finding::new(
            "finding-1",
            Category::MissingAccessibleName,
            Severity::Serious,
            "O botão não possui nome acessível",
            "Uma pessoa usando leitor de tela pode não identificar a ação.",
            sample_element(),
            vec![sample_evidence()],
        )?
        .with_interpretation(AiInterpretation {
            possible_intent: "Adicionar aos favoritos".to_owned(),
            explanation: "O botão está dentro de um card de produto ao lado de 'Comprar agora'."
                .to_owned(),
            suggested_fix: "<button id=\"fav-btn\" aria-label=\"Adicionar aos favoritos\">"
                .to_owned(),
            confidence,
            requires_human_review: true,
        });

        let report = ScanReport::new(target, Some("Vitrine".to_owned()), vec![finding]);
        let summary = report.summary();

        assert_eq!(
            summary,
            SeveritySummary {
                total: 1,
                critical: 0,
                serious: 1,
                moderate: 0,
                minor: 0,
            }
        );

        let serialized = serde_json::to_string_pretty(&report);
        assert!(serialized.is_ok());

        Ok(())
    }
}
