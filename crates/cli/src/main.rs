//! Command-line entrypoint for A11y Copilot.

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use a11y_core::{ScanReport, ScanTarget, Severity};
use a11y_reporters::{JsonReporter, ReportFormatter, TerminalReporter};
use a11y_scanner::{AxeEngineAdapter, AxeEngineConfig, ScanOrchestrator};
use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};

const EXIT_CODE_FINDINGS_THRESHOLD: u8 = 2;
const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// Rust-first accessibility engineering copilot.
#[derive(Debug, Parser)]
#[command(
    name = "a11y",
    version,
    about = "Rust-first accessibility engineering copilot"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Scan a URL (`http://`, `https://`, or `file://`) for accessibility findings.
    Scan(ScanArgs),
}

#[derive(Debug, Args)]
struct ScanArgs {
    /// Target URL to analyze (supports `http://`, `https://`, and `file://`).
    target: String,

    /// Output format written to `stdout`.
    #[arg(long, value_enum, default_value_t = OutputFormat::Terminal)]
    format: OutputFormat,

    /// Maximum execution time in seconds for the browser runner subprocess.
    #[arg(
        long,
        default_value_t = DEFAULT_TIMEOUT_SECS,
        value_parser = clap::value_parser!(u64).range(1..)
    )]
    timeout_secs: u64,

    /// Explicit path to `browser/playwright-runner/src/scan.ts`.
    #[arg(long)]
    runner_path: Option<PathBuf>,

    /// Return exit code 2 when any finding has this severity or higher.
    #[arg(long, value_enum)]
    fail_on: Option<SeverityThreshold>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum OutputFormat {
    Terminal,
    Json,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum SeverityThreshold {
    Minor,
    Moderate,
    Serious,
    Critical,
}

impl SeverityThreshold {
    const fn to_severity(self) -> Severity {
        match self {
            Self::Minor => Severity::Minor,
            Self::Moderate => Severity::Moderate,
            Self::Serious => Severity::Serious,
            Self::Critical => Severity::Critical,
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    let mut stdout = io::stdout().lock();
    match run(cli, &mut stdout).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("Error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run<W: Write>(cli: Cli, writer: &mut W) -> Result<ExitCode> {
    match cli.command {
        Commands::Scan(args) => run_scan(args, writer).await,
    }
}

async fn run_scan<W: Write>(args: ScanArgs, writer: &mut W) -> Result<ExitCode> {
    // Validate the target domain invariant before locating or spawning any browser subprocess.
    let target = ScanTarget::new(&args.target).context("invalid scan target")?;

    let timeout = Duration::from_secs(args.timeout_secs);
    let config = AxeEngineConfig::discover(args.runner_path, timeout)
        .context("failed to locate Playwright accessibility runner")?;

    let orchestrator = ScanOrchestrator::new(vec![Box::new(AxeEngineAdapter::new(config))])
        .context("failed to initialize scan orchestrator")?;

    let report = orchestrator
        .scan(&target)
        .await
        .with_context(|| format!("accessibility scan failed for `{}`", target.as_str()))?;

    let rendered = match args.format {
        OutputFormat::Terminal => TerminalReporter::new().format(&report)?,
        OutputFormat::Json => JsonReporter::new().format(&report)?,
    };

    if rendered.ends_with('\n') {
        write!(writer, "{rendered}")?;
    } else {
        writeln!(writer, "{rendered}")?;
    }

    if exceeds_fail_threshold(&report, args.fail_on) {
        return Ok(ExitCode::from(EXIT_CODE_FINDINGS_THRESHOLD));
    }

    Ok(ExitCode::SUCCESS)
}

fn exceeds_fail_threshold(report: &ScanReport, threshold: Option<SeverityThreshold>) -> bool {
    let Some(min_severity) = threshold.map(SeverityThreshold::to_severity) else {
        return false;
    };

    report
        .findings
        .iter()
        .any(|finding| finding.severity >= min_severity)
}

#[cfg(test)]
mod tests {
    use super::*;
    use a11y_core::{Category, DomainError, ElementContext, Evidence, Finding};

    #[test]
    fn parses_scan_command_with_defaults() -> Result<(), clap::Error> {
        let cli = Cli::try_parse_from(["a11y", "scan", "https://example.com"])?;
        let Commands::Scan(args) = cli.command;

        assert_eq!(args.target, "https://example.com");
        assert_eq!(args.format, OutputFormat::Terminal);
        assert_eq!(args.timeout_secs, 30);
        assert_eq!(args.runner_path, None);
        assert_eq!(args.fail_on, None);
        Ok(())
    }

    #[test]
    fn parses_scan_command_with_all_flags() -> Result<(), clap::Error> {
        let cli = Cli::try_parse_from([
            "a11y",
            "scan",
            "file:///tmp/page.html",
            "--format",
            "json",
            "--timeout-secs",
            "45",
            "--runner-path",
            "/tmp/scan.ts",
            "--fail-on",
            "serious",
        ])?;
        let Commands::Scan(args) = cli.command;

        assert_eq!(args.target, "file:///tmp/page.html");
        assert_eq!(args.format, OutputFormat::Json);
        assert_eq!(args.timeout_secs, 45);
        assert_eq!(args.runner_path, Some(PathBuf::from("/tmp/scan.ts")));
        assert_eq!(args.fail_on, Some(SeverityThreshold::Serious));
        Ok(())
    }

    #[tokio::test]
    async fn rejects_invalid_target_before_runner_lookup() {
        let args = ScanArgs {
            target: "ftp://example.com".to_owned(),
            format: OutputFormat::Terminal,
            timeout_secs: 5,
            runner_path: Some(PathBuf::from("/definitely/missing/scan.ts")),
            fail_on: None,
        };

        let mut buffer = Vec::new();
        let result = run_scan(args, &mut buffer).await;
        assert!(result.is_err());

        if let Err(err) = result {
            let domain_err = err.downcast_ref::<DomainError>();
            assert_eq!(
                domain_err,
                Some(&DomainError::UnsupportedUrlScheme(
                    "ftp://example.com".to_owned()
                ))
            );
        }
        assert_eq!(buffer, Vec::<u8>::new());
    }

    #[test]
    fn fail_on_threshold_evaluates_severity_ordering() -> Result<(), DomainError> {
        let target = ScanTarget::new("https://example.com")?;
        let finding = Finding::new(
            "axe:button-name:1",
            Category::MissingAccessibleName,
            Severity::Serious,
            "Buttons must have discernible text",
            "Ensure buttons have discernible text",
            ElementContext {
                selector: "#fav-btn".to_owned(),
                html_snippet: "<button id=\"fav-btn\"></button>".to_owned(),
                role: None,
                accessible_name: None,
                nearby_text: None,
            },
            vec![Evidence {
                engine: "axe-core".to_owned(),
                rule_id: "button-name".to_owned(),
                summary: "Element has no inner text".to_owned(),
            }],
        )?;
        let report = ScanReport::new(target, None, vec![finding]);

        assert!(!exceeds_fail_threshold(&report, None));
        assert!(exceeds_fail_threshold(
            &report,
            Some(SeverityThreshold::Minor)
        ));
        assert!(exceeds_fail_threshold(
            &report,
            Some(SeverityThreshold::Serious)
        ));
        assert!(!exceeds_fail_threshold(
            &report,
            Some(SeverityThreshold::Critical)
        ));

        Ok(())
    }
}
