//! Translates raw `axe-core` runner payloads into canonical [`a11y_core::Finding`] values.

use a11y_core::{Category, ElementContext, Evidence, Finding, Severity};

use crate::axe::contract::{AxeNodeDto, RunnerSuccessPayload};
use crate::engine::{EngineError, EngineScanOutput};

const DEFAULT_ENGINE_NAME: &str = "axe-core";

/// Normalizes a validated [`RunnerSuccessPayload`] into [`EngineScanOutput`].
pub(crate) fn normalize_response(
    payload: RunnerSuccessPayload,
) -> Result<EngineScanOutput, EngineError> {
    let engine_name = payload
        .engine
        .map(|meta| meta.name)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_ENGINE_NAME.to_owned());

    let page_title = payload
        .page_title
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty());

    let mut findings = Vec::new();

    for violation in payload.violations {
        let category = map_category(&violation.id);
        let severity = map_severity(violation.impact.as_deref());
        let title = if violation.help.trim().is_empty() {
            violation.id.clone()
        } else {
            violation.help.trim().to_owned()
        };
        let user_impact = build_user_impact(&violation.description, &violation.help_url, &title);

        let nodes = if violation.nodes.is_empty() {
            vec![AxeNodeDto {
                target: vec!["<document>".to_owned()],
                html: String::new(),
                failure_summary: None,
            }]
        } else {
            violation.nodes
        };

        for (index, node) in nodes.into_iter().enumerate() {
            let finding_id = format!("axe:{}:{}", violation.id, index + 1);
            let selector = if node.target.is_empty() {
                "<unknown>".to_owned()
            } else {
                node.target.join(" >> ")
            };

            let summary = node
                .failure_summary
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| user_impact.clone());

            let element = ElementContext {
                selector,
                html_snippet: node.html,
                role: None,
                accessible_name: None,
                nearby_text: None,
            };

            let evidence = vec![Evidence {
                engine: engine_name.clone(),
                rule_id: violation.id.clone(),
                summary,
            }];

            let finding = Finding::new(
                finding_id,
                category.clone(),
                severity,
                title.clone(),
                user_impact.clone(),
                element,
                evidence,
            )?;

            findings.push(finding);
        }
    }

    Ok(EngineScanOutput {
        engine_name,
        page_title,
        findings,
    })
}

fn build_user_impact(description: &str, help_url: &str, fallback: &str) -> String {
    let base = if description.trim().is_empty() {
        fallback.trim()
    } else {
        description.trim()
    };

    if help_url.trim().is_empty() {
        base.to_owned()
    } else {
        format!("{base} (Reference: {})", help_url.trim())
    }
}

fn map_category(rule_id: &str) -> Category {
    match rule_id {
        "button-name"
        | "link-name"
        | "input-button-name"
        | "aria-command-name"
        | "aria-input-field-name" => Category::MissingAccessibleName,

        "image-alt" | "svg-img-alt" | "input-image-alt" | "area-alt" | "object-alt"
        | "role-img-alt" => Category::MissingTextAlternative,

        "label" | "select-name" | "aria-toggle-field-name" => Category::MissingFormLabel,

        "heading-order" | "empty-heading" | "page-has-heading-one" => Category::HeadingOrder,

        "color-contrast" | "color-contrast-enhanced" => Category::ColorContrast,

        "nested-interactive"
        | "scrollable-region-focusable"
        | "aria-roles"
        | "aria-valid-attr"
        | "aria-required-attr"
        | "tabindex" => Category::InteractiveSemantics,

        other => Category::Other(other.to_owned()),
    }
}

fn map_severity(impact: Option<&str>) -> Severity {
    match impact {
        Some("critical") => Severity::Critical,
        Some("serious") => Severity::Serious,
        Some("moderate") => Severity::Moderate,
        _ => Severity::Minor,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axe::contract::parse_runner_response;

    #[test]
    fn normalizes_axe_button_name_and_other_rules_into_domain_findings() -> Result<(), EngineError>
    {
        let raw = r##"{
            "contract_version": "1.0",
            "status": "ok",
            "url": "file:///fixtures/ambiguous-buttons.html",
            "page_title": "Vitrine",
            "engine": { "name": "axe-core", "version": "4.10.2" },
            "violations": [
                {
                    "id": "button-name",
                    "impact": "critical",
                    "help": "Buttons must have discernible text",
                    "description": "Ensure buttons have discernible text",
                    "help_url": "https://dequeuniversity.com/rules/axe/4.10/button-name",
                    "tags": ["wcag2a", "wcag412"],
                    "nodes": [
                        {
                            "target": ["#fav-btn"],
                            "html": "<button id=\"fav-btn\"><svg aria-hidden=\"true\"></svg></button>",
                            "failure_summary": "Element does not have inner text that is visible to screen readers"
                        },
                        {
                            "target": ["#like-btn"],
                            "html": "<button id=\"like-btn\"><svg aria-hidden=\"true\"></svg></button>",
                            "failure_summary": "Element does not have inner text that is visible to screen readers"
                        }
                    ]
                },
                {
                    "id": "color-contrast",
                    "impact": "serious",
                    "help": "Elements must meet minimum color contrast ratio thresholds",
                    "description": "Ensure the contrast between foreground and background colors meets WCAG 2 AA minimum contrast ratio thresholds",
                    "help_url": "",
                    "tags": ["wcag2aa"],
                    "nodes": [
                        {
                            "target": [".price"],
                            "html": "<p class=\"price\">R$ 599,00</p>",
                            "failure_summary": null
                        }
                    ]
                },
                {
                    "id": "custom-future-rule",
                    "impact": "moderate",
                    "help": "Custom rule help",
                    "description": "Custom rule description",
                    "help_url": "",
                    "tags": [],
                    "nodes": [
                        {
                            "target": ["main"],
                            "html": "<main></main>",
                            "failure_summary": "Custom summary"
                        }
                    ]
                }
            ]
        }"##;

        let parsed = parse_runner_response(raw, "")?;
        let output = normalize_response(parsed)?;

        assert_eq!(output.engine_name, "axe-core");
        assert_eq!(output.page_title.as_deref(), Some("Vitrine"));
        assert_eq!(output.findings.len(), 4);

        let fav = &output.findings[0];
        assert_eq!(fav.id, "axe:button-name:1");
        assert_eq!(fav.category, Category::MissingAccessibleName);
        assert_eq!(fav.severity, Severity::Critical);
        assert_eq!(fav.element.selector, "#fav-btn");
        assert_eq!(fav.evidence.len(), 1);
        assert_eq!(fav.evidence[0].engine, "axe-core");
        assert_eq!(fav.evidence[0].rule_id, "button-name");
        assert!(fav.interpretation.is_none());

        let like = &output.findings[1];
        assert_eq!(like.id, "axe:button-name:2");
        assert_eq!(like.element.selector, "#like-btn");

        let contrast = &output.findings[2];
        assert_eq!(contrast.category, Category::ColorContrast);
        assert_eq!(contrast.severity, Severity::Serious);
        assert_ne!(contrast.evidence[0].summary, "");

        let custom = &output.findings[3];
        assert_eq!(
            custom.category,
            Category::Other("custom-future-rule".to_owned())
        );
        assert_eq!(custom.severity, Severity::Moderate);

        Ok(())
    }

    #[test]
    fn maps_expected_categories_and_severities() {
        assert_eq!(map_category("image-alt"), Category::MissingTextAlternative);
        assert_eq!(map_category("label"), Category::MissingFormLabel);
        assert_eq!(map_category("heading-order"), Category::HeadingOrder);
        assert_eq!(
            map_category("nested-interactive"),
            Category::InteractiveSemantics
        );
        assert_eq!(map_severity(Some("critical")), Severity::Critical);
        assert_eq!(map_severity(Some("serious")), Severity::Serious);
        assert_eq!(map_severity(Some("moderate")), Severity::Moderate);
        assert_eq!(map_severity(Some("minor")), Severity::Minor);
        assert_eq!(map_severity(None), Severity::Minor);
    }

    #[test]
    fn joins_multi_frame_target_selectors_with_frame_separator() -> Result<(), EngineError> {
        let raw = r##"{
            "contract_version": "1.0",
            "status": "ok",
            "violations": [
                {
                    "id": "button-name",
                    "impact": "critical",
                    "help": "Buttons must have discernible text",
                    "description": "Ensure buttons have discernible text",
                    "nodes": [
                        {
                            "target": ["iframe#checkout", "#pay-btn"],
                            "html": "<button id=\"pay-btn\"></button>",
                            "failure_summary": "Missing text"
                        }
                    ]
                }
            ]
        }"##;

        let parsed = parse_runner_response(raw, "")?;
        let output = normalize_response(parsed)?;

        assert_eq!(output.findings.len(), 1);
        assert_eq!(
            output.findings[0].element.selector,
            "iframe#checkout >> #pay-btn"
        );
        Ok(())
    }
}
