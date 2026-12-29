# Agent & Repository Guardrails

## No Code Comments Policy

- **Do NOT write comments in source code** (`//`, `///`, `//!`, `/* ... */`, `/** ... */`) in any `.rs`, `.ts`, `.js`, or `.mjs` file.
- Code must be self-documenting through clear types, module boundaries, and descriptive function/variable names.
- Architectural context and rationale belong in `docs/adr/` and `specs/`, never inline in code.
- For `clap` CLI descriptions, use explicit `#[command(about = "...")]` and `#[arg(help = "...")]` attributes instead of `///` doc comments.
- This rule is enforced automatically in CI via `node scripts/check-no-comments.mjs`.

## Quality & Architecture Rules

- Respect ADRs 0001–0003: never expose `axe-core` or Playwright schemas outside `crates/scanner`, and always separate deterministic `Evidence` from probabilistic `AiInterpretation`.
- Never use `.unwrap()` in Rust code (production or tests).
- Before finishing any change, verify:
  - `node scripts/check-no-comments.mjs`
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`
