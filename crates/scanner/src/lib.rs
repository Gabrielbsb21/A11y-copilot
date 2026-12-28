//! Scanner orchestration and engine adapters for A11y Copilot.
//!
//! Per [ADR 0001](../../docs/adr/0001-pluggable-accessibility-engines.md), external
//! accessibility engine schemas (such as `axe-core`) stay strictly private inside
//! their adapter modules and are normalized into [`a11y_core::Finding`].

mod axe;
mod engine;
mod orchestrator;

pub use a11y_core::domain_version;
pub use axe::{AxeEngineAdapter, AxeEngineConfig};
pub use engine::{AccessibilityEngine, EngineError, EngineScanOutput};
pub use orchestrator::ScanOrchestrator;
