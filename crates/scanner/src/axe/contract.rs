//! Versioned JSON contract (`1.0`) between `crates/scanner` and `browser/playwright-runner`.
//!
//! All types in this module remain `pub(crate)` so third-party schemas never leak into
//! the public domain or reporter crates (ADR 0001).

use serde::{Deserialize, Serialize};

use crate::engine::EngineError;

/// Version of the `stdin`/`stdout` JSON contract spoken with `browser/playwright-runner`.
pub(crate) const CONTRACT_VERSION: &str = "1.0";

/// Payload written to `browser/playwright-runner` over `stdin`.
#[derive(Debug, Serialize)]
pub(crate) struct RunnerRequest<'a> {
    pub(crate) contract_version: &'static str,
    pub(crate) url: &'a str,
    pub(crate) timeout_ms: u64,
}

/// Engine version metadata returned by the runner.
#[derive(Debug, Deserialize)]
pub(crate) struct EngineMetadataDto {
    pub(crate) name: String,
}

/// Affected DOM node inside an `axe-core` violation.
#[derive(Debug, Deserialize)]
pub(crate) struct AxeNodeDto {
    #[serde(default)]
    pub(crate) target: Vec<String>,
    #[serde(default)]
    pub(crate) html: String,
    #[serde(default)]
    pub(crate) failure_summary: Option<String>,
}

/// Raw `axe-core` violation payload returned by the runner.
#[derive(Debug, Deserialize)]
pub(crate) struct AxeViolationDto {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) impact: Option<String>,
    #[serde(default)]
    pub(crate) help: String,
    #[serde(default)]
    pub(crate) description: String,
    #[serde(default)]
    pub(crate) help_url: String,
    #[serde(default)]
    pub(crate) nodes: Vec<AxeNodeDto>,
}

/// Structured error payload returned by the runner when `status == "error"`.
#[derive(Debug, Deserialize)]
pub(crate) struct RunnerErrorDetailDto {
    pub(crate) code: String,
    pub(crate) message: String,
}

/// Flexible raw envelope parsed before checking contract version and status.
#[derive(Debug, Deserialize)]
struct RawRunnerResponse {
    contract_version: String,
    status: String,
    #[serde(default)]
    page_title: Option<String>,
    #[serde(default)]
    engine: Option<EngineMetadataDto>,
    #[serde(default)]
    violations: Vec<AxeViolationDto>,
    #[serde(default)]
    error: Option<RunnerErrorDetailDto>,
}

/// Validated success payload extracted from [`RawRunnerResponse`].
#[derive(Debug)]
pub(crate) struct RunnerSuccessPayload {
    pub(crate) page_title: Option<String>,
    pub(crate) engine: Option<EngineMetadataDto>,
    pub(crate) violations: Vec<AxeViolationDto>,
}

/// Parses and validates a raw JSON response produced on the runner's `stdout`.
pub(crate) fn parse_runner_response(
    raw_stdout: &str,
    raw_stderr: &str,
) -> Result<RunnerSuccessPayload, EngineError> {
    let parsed: RawRunnerResponse =
        serde_json::from_str(raw_stdout.trim()).map_err(|err| EngineError::InvalidOutput {
            message: format!("failed to parse runner JSON: {err}"),
            stderr: raw_stderr.trim().to_owned(),
        })?;

    if parsed.contract_version != CONTRACT_VERSION {
        return Err(EngineError::UnsupportedContractVersion {
            expected: CONTRACT_VERSION,
            received: parsed.contract_version,
        });
    }

    match parsed.status.as_str() {
        "ok" => Ok(RunnerSuccessPayload {
            page_title: parsed.page_title,
            engine: parsed.engine,
            violations: parsed.violations,
        }),
        "error" => {
            let detail = parsed.error.unwrap_or_else(|| RunnerErrorDetailDto {
                code: "RUNNER_ERROR".to_owned(),
                message: "runner returned status 'error' without an error payload".to_owned(),
            });
            Err(EngineError::RunnerReportedError {
                code: detail.code,
                message: detail.message,
            })
        }
        other => Err(EngineError::InvalidOutput {
            message: format!("unexpected runner status `{other}` (expected `ok` or `error`)"),
            stderr: raw_stderr.trim().to_owned(),
        }),
    }
}
