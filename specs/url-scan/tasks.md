# Tasks: URL Accessibility Scan (`url-scan` / M1)

## Browser Runner (`browser/playwright-runner`)
- [x] Initialize `package.json` and `tsconfig.json` for native Node.js TypeScript execution (`erasableSyntaxOnly`, `verbatimModuleSyntax`).
- [x] Implement versioned JSON contract (`1.0`) in `src/contract.ts`.
- [x] Implement Playwright + `@axe-core/playwright` runner in `src/scan.ts` (`stdin`/`stdout` JSON, diagnostics restricted to `stderr`, guaranteed browser cleanup).

## Scanner & Engine Adapter (`crates/scanner`)
- [x] Define `AccessibilityEngine` trait, `EngineScanOutput`, and `EngineError`.
- [x] Implement `ScanOrchestrator` with deterministic finding ordering.
- [x] Implement private `axe-core` contract DTOs and normalizer (`axe/contract.rs`, `axe/normalizer.rs`).
- [x] Implement `AxeEngineAdapter` with runner auto-discovery, timeout kill-on-drop, and structured error handling.
- [x] Add unit and failure-mode tests (malformed JSON, unsupported contract version, runner error payload, non-zero exit crash, timeout, missing script).

## Reporters (`crates/reporters`)
- [x] Define `ReportFormatter` trait and `ReportError`.
- [x] Implement `TerminalReporter` preserving explicit separation between deterministic `Evidence` and optional `AiInterpretation`.
- [x] Implement `JsonReporter` emitting a schema-versioned (`1.0`) JSON envelope with `summary` and `findings`.

## CLI (`crates/cli`)
- [x] Implement `a11y scan <TARGET> [--format terminal|json] [--timeout-secs N] [--runner-path PATH] [--fail-on SEVERITY]`.
- [x] Validate `ScanTarget` before runner lookup or subprocess spawn.
- [x] Enforce clean `stdout` for reports, `stderr` for errors, and exit codes (`0`, `1`, `2`).

## Verification & CI
- [x] Update `README.md` with runner setup and CLI usage examples.
- [x] Add `browser-e2e` job to `.github/workflows/ci.yml` validating `fixtures/ambiguous-buttons.html`.
- [x] Run `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `npm run typecheck`, and real Playwright E2E scan.
