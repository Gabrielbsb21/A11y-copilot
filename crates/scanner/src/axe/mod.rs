//! Private adapter boundary for `axe-core` executed via `browser/playwright-runner`.

mod adapter;
mod contract;
mod normalizer;

pub use adapter::{AxeEngineAdapter, AxeEngineConfig};
