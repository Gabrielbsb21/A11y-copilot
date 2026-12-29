//! Subprocess adapter executing `browser/playwright-runner` over versioned JSON (`stdin`/`stdout`).

use std::env;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use a11y_core::ScanTarget;
use async_trait::async_trait;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;
use tracing::{debug, warn};

use crate::axe::contract::{CONTRACT_VERSION, RunnerRequest, parse_runner_response};
use crate::axe::normalizer::normalize_response;
use crate::engine::{AccessibilityEngine, EngineError, EngineScanOutput};

const DEFAULT_RUNNER_RELATIVE_PATH: &str = "browser/playwright-runner/src/scan.ts";
const RUNNER_PATH_ENV: &str = "A11Y_RUNNER_PATH";
const NODE_BIN_ENV: &str = "A11Y_NODE_BIN";
const DEFAULT_TIMEOUT_SECS: u64 = 30;
const SUBPROCESS_GRACE_PERIOD: Duration = Duration::from_secs(5);

/// Configuration for [`AxeEngineAdapter`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxeEngineConfig {
    /// Path or binary name for Node.js (defaults to `A11Y_NODE_BIN` or `"node"`).
    pub node_binary: PathBuf,
    /// Path to `browser/playwright-runner/src/scan.ts`.
    pub runner_script: PathBuf,
    /// Maximum time allowed for the runner subprocess to complete.
    pub timeout: Duration,
}

impl AxeEngineConfig {
    /// Constructs a configuration with an explicit runner script path and default timeout.
    #[must_use]
    pub fn new(runner_script: impl Into<PathBuf>) -> Self {
        Self {
            node_binary: default_node_binary(),
            runner_script: runner_script.into(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
        }
    }

    /// Discovers the Playwright runner script using the precedence:
    /// 1. `explicit_runner_path` (CLI flag)
    /// 2. `A11Y_RUNNER_PATH` environment variable
    /// 3. `browser/playwright-runner/src/scan.ts` walking up from current directory
    /// 4. `browser/playwright-runner/src/scan.ts` walking up from the current executable
    ///
    /// # Errors
    /// Returns [`EngineError::RunnerNotFound`] if no valid runner script file is found.
    pub fn discover(
        explicit_runner_path: Option<PathBuf>,
        timeout: Duration,
    ) -> Result<Self, EngineError> {
        let runner_script = if let Some(path) = explicit_runner_path {
            if path.is_file() {
                path
            } else {
                return Err(EngineError::RunnerNotFound(path));
            }
        } else if let Some(env_path) = env::var_os(RUNNER_PATH_ENV).filter(|v| !v.is_empty()) {
            let path = PathBuf::from(env_path);
            if path.is_file() {
                path
            } else {
                return Err(EngineError::RunnerNotFound(path));
            }
        } else if let Some(found) = discover_from_ancestors() {
            found
        } else {
            return Err(EngineError::RunnerNotFound(PathBuf::from(
                DEFAULT_RUNNER_RELATIVE_PATH,
            )));
        };

        Ok(Self {
            node_binary: default_node_binary(),
            runner_script,
            timeout,
        })
    }
}

fn default_node_binary() -> PathBuf {
    env::var_os(NODE_BIN_ENV)
        .filter(|value| !value.is_empty())
        .map_or_else(|| PathBuf::from("node"), PathBuf::from)
}

fn discover_from_ancestors() -> Option<PathBuf> {
    if let Ok(cwd) = env::current_dir()
        && let Some(found) = search_ancestors(&cwd)
    {
        return Some(found);
    }

    if let Ok(exe) = env::current_exe()
        && let Some(parent) = exe.parent()
        && let Some(found) = search_ancestors(parent)
    {
        return Some(found);
    }

    None
}

fn search_ancestors(start: &Path) -> Option<PathBuf> {
    for ancestor in start.ancestors() {
        let candidate = ancestor.join(DEFAULT_RUNNER_RELATIVE_PATH);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// [`AccessibilityEngine`] adapter that delegates browser execution to `browser/playwright-runner`.
#[derive(Debug, Clone)]
pub struct AxeEngineAdapter {
    config: AxeEngineConfig,
}

impl AxeEngineAdapter {
    /// Creates a new [`AxeEngineAdapter`] from the given [`AxeEngineConfig`].
    #[must_use]
    pub const fn new(config: AxeEngineConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl AccessibilityEngine for AxeEngineAdapter {
    fn name(&self) -> &'static str {
        "axe-core"
    }

    async fn analyze(&self, target: &ScanTarget) -> Result<EngineScanOutput, EngineError> {
        if !self.config.runner_script.is_file() {
            return Err(EngineError::RunnerNotFound(
                self.config.runner_script.clone(),
            ));
        }

        let timeout_ms = u64::try_from(self.config.timeout.as_millis()).unwrap_or(u64::MAX);
        let request = RunnerRequest {
            contract_version: CONTRACT_VERSION,
            url: target.as_str(),
            timeout_ms,
        };
        let serialized_request =
            serde_json::to_vec(&request).map_err(|err| EngineError::InvalidOutput {
                message: format!("failed to serialize runner request: {err}"),
                stderr: String::new(),
            })?;

        debug!(
            node = %self.config.node_binary.display(),
            script = %self.config.runner_script.display(),
            target = target.as_str(),
            timeout_ms,
            "spawning playwright-runner subprocess"
        );

        let mut child = Command::new(&self.config.node_binary)
            .arg(&self.config.runner_script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|source| EngineError::SpawnFailed {
                command: self.config.node_binary.display().to_string(),
                source,
            })?;

        if let Some(mut stdin) = child.stdin.take() {
            if let Err(err) = stdin.write_all(&serialized_request).await
                && err.kind() != std::io::ErrorKind::BrokenPipe
            {
                return Err(EngineError::Io(err));
            }
            if let Err(err) = stdin.shutdown().await
                && err.kind() != std::io::ErrorKind::BrokenPipe
            {
                return Err(EngineError::Io(err));
            }
        }

        let outer_timeout = outer_process_timeout(self.config.timeout);
        let output = timeout(outer_timeout, child.wait_with_output())
            .await
            .map_err(|_| {
                warn!(
                    timeout = ?self.config.timeout,
                    outer_timeout = ?outer_timeout,
                    "playwright-runner timed out; process killed"
                );
                EngineError::Timeout(self.config.timeout)
            })??;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        if !stderr.trim().is_empty() {
            debug!(
                stderr = stderr.trim(),
                "playwright-runner diagnostic output"
            );
        }

        if !output.status.success() {
            // If the runner emitted a structured contract response before exiting non-zero,
            // surface that typed error rather than a generic process crash.
            if !stdout.trim().is_empty()
                && let Err(
                    err @ (EngineError::RunnerReportedError { .. }
                    | EngineError::UnsupportedContractVersion { .. }),
                ) = parse_runner_response(&stdout, &stderr)
            {
                return Err(err);
            }

            return Err(EngineError::ProcessFailed {
                exit_code: output.status.code(),
                stderr: stderr.trim().to_owned(),
            });
        }

        let payload = parse_runner_response(&stdout, &stderr)?;
        normalize_response(payload)
    }
}

fn outer_process_timeout(inner_timeout: Duration) -> Duration {
    // Allow Playwright a bounded grace period to close Chromium cleanly and emit a
    // structured `TIMEOUT` response before Rust hard-kills the subprocess.
    let grace = if inner_timeout >= SUBPROCESS_GRACE_PERIOD {
        SUBPROCESS_GRACE_PERIOD
    } else {
        inner_timeout
    };
    inner_timeout.saturating_add(grace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use a11y_core::{Category, Severity};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempScript {
        path: PathBuf,
    }

    impl TempScript {
        fn new(body: &str) -> Result<Self, std::io::Error> {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "a11y-scanner-mock-{}-{unique}.mjs",
                std::process::id()
            ));
            fs::write(&path, body)?;
            Ok(Self { path })
        }

        fn config(&self, timeout: Duration) -> AxeEngineConfig {
            AxeEngineConfig {
                node_binary: PathBuf::from("node"),
                runner_script: self.path.clone(),
                timeout,
            }
        }
    }

    impl Drop for TempScript {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    #[tokio::test]
    async fn returns_runner_not_found_when_script_missing() -> Result<(), EngineError> {
        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(AxeEngineConfig::new("/nonexistent/a11y/scan.ts"));
        let result = adapter.analyze(&target).await;
        assert!(matches!(result, Err(EngineError::RunnerNotFound(_))));
        Ok(())
    }

    #[tokio::test]
    async fn parses_valid_mock_runner_response() -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new(
            r##"
            const chunks = [];
            for await (const chunk of process.stdin) chunks.push(chunk);
            const req = JSON.parse(Buffer.concat(chunks).toString("utf8"));
            process.stderr.write("diagnostic log must not break stdout JSON\n");
            process.stdout.write(JSON.stringify({
                contract_version: "1.0",
                status: "ok",
                url: req.url,
                page_title: "Mock Page",
                engine: { name: "axe-core", version: "4.10.2" },
                violations: [{
                    id: "button-name",
                    impact: "critical",
                    help: "Buttons must have discernible text",
                    description: "Ensure buttons have discernible text",
                    help_url: "https://example.com/button-name",
                    tags: ["wcag2a"],
                    nodes: [{
                        target: ["#fav-btn"],
                        html: "<button id=\"fav-btn\"></button>",
                        failure_summary: "Element does not have inner text"
                    }]
                }]
            }));
            "##,
        )?;

        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_secs(5)));
        let output = adapter.analyze(&target).await?;

        assert_eq!(output.page_title.as_deref(), Some("Mock Page"));
        assert_eq!(output.findings.len(), 1);
        assert_eq!(output.findings[0].category, Category::MissingAccessibleName);
        assert_eq!(output.findings[0].severity, Severity::Critical);
        assert_eq!(output.findings[0].element.selector, "#fav-btn");
        Ok(())
    }

    #[tokio::test]
    async fn fails_on_malformed_json_output() -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new(
            r#"
            process.stderr.write("warning before bad json\n");
            process.stdout.write("{not-valid-json");
            "#,
        )?;

        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_secs(5)));
        let result = adapter.analyze(&target).await;

        assert!(matches!(result, Err(EngineError::InvalidOutput { .. })));
        Ok(())
    }

    #[tokio::test]
    async fn fails_on_unsupported_contract_version() -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new(
            r#"
            process.stdout.write(JSON.stringify({
                contract_version: "2.0",
                status: "ok",
                violations: []
            }));
            "#,
        )?;

        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_secs(5)));
        let result = adapter.analyze(&target).await;

        assert!(matches!(
            result,
            Err(EngineError::UnsupportedContractVersion {
                expected: "1.0",
                received
            }) if received == "2.0"
        ));
        Ok(())
    }

    #[tokio::test]
    async fn surfaces_structured_runner_error_even_on_nonzero_exit()
    -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new(
            r#"
            process.stderr.write("stack trace detail\n");
            process.stdout.write(JSON.stringify({
                contract_version: "1.0",
                status: "error",
                error: {
                    code: "NAVIGATION_FAILED",
                    message: "net::ERR_NAME_NOT_RESOLVED"
                }
            }));
            process.exit(1);
            "#,
        )?;

        let target = ScanTarget::new("https://invalid.local")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_secs(5)));
        let result = adapter.analyze(&target).await;

        assert!(matches!(
            result,
            Err(EngineError::RunnerReportedError { code, message })
                if code == "NAVIGATION_FAILED" && message == "net::ERR_NAME_NOT_RESOLVED"
        ));
        Ok(())
    }

    #[tokio::test]
    async fn surfaces_process_failed_when_nonzero_exit_has_no_contract_json()
    -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new(
            r#"
            process.stderr.write("fatal crash\n");
            process.exit(2);
            "#,
        )?;

        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_secs(5)));
        let result = adapter.analyze(&target).await;

        assert!(matches!(
            result,
            Err(EngineError::ProcessFailed {
                exit_code: Some(2),
                stderr
            }) if stderr.contains("fatal crash")
        ));
        Ok(())
    }

    #[tokio::test]
    async fn kills_subprocess_and_returns_timeout_error() -> Result<(), Box<dyn std::error::Error>>
    {
        let script = TempScript::new(
            r#"
            setTimeout(() => {
                process.stdout.write(JSON.stringify({
                    contract_version: "1.0",
                    status: "ok",
                    violations: []
                }));
            }, 5000);
            "#,
        )?;

        let target = ScanTarget::new("https://example.com")?;
        let adapter = AxeEngineAdapter::new(script.config(Duration::from_millis(150)));
        let result = adapter.analyze(&target).await;

        assert!(matches!(result, Err(EngineError::Timeout(_))));
        Ok(())
    }

    #[test]
    fn outer_process_timeout_adds_bounded_grace_period() {
        assert_eq!(
            outer_process_timeout(Duration::from_secs(30)),
            Duration::from_secs(35)
        );
        assert_eq!(
            outer_process_timeout(Duration::from_secs(5)),
            Duration::from_secs(10)
        );
        assert_eq!(
            outer_process_timeout(Duration::from_millis(150)),
            Duration::from_millis(300)
        );
    }

    #[test]
    fn discover_prefers_explicit_path_and_rejects_missing_explicit_path()
    -> Result<(), Box<dyn std::error::Error>> {
        let script = TempScript::new("// stub")?;
        let discovered =
            AxeEngineConfig::discover(Some(script.path.clone()), Duration::from_secs(12))?;
        assert_eq!(discovered.runner_script, script.path);
        assert_eq!(discovered.timeout, Duration::from_secs(12));

        let missing = AxeEngineConfig::discover(
            Some(PathBuf::from("/definitely/missing/a11y-runner.ts")),
            Duration::from_secs(12),
        );
        assert!(matches!(missing, Err(EngineError::RunnerNotFound(_))));
        Ok(())
    }

    #[test]
    fn discover_finds_workspace_playwright_runner_from_ancestors()
    -> Result<(), Box<dyn std::error::Error>> {
        let discovered = AxeEngineConfig::discover(None, Duration::from_secs(20))?;
        assert!(
            discovered
                .runner_script
                .ends_with(DEFAULT_RUNNER_RELATIVE_PATH)
        );
        assert!(discovered.runner_script.is_file());
        Ok(())
    }
}
