//! REQ-038 `mf-worker`：消费 `mf-usage:stream` 幂等落库（usage/attempts/items/ledger/wallet）、
//! 汇率抓取与设置重算、Redis↔PG 对账、孤儿预留回收、DLQ/重试与 spool 补投。

pub mod config;
pub mod consumer;
pub mod event;
pub mod fx;
pub mod metrics;
pub mod persist;
pub mod reconcile;
pub mod redis_util;
pub mod runtime;
pub mod spool;

pub use config::WorkerConfig;
pub use metrics::WorkerMetrics;
pub use runtime::{run_worker, run_worker_with_metrics, WorkerRunSummary};
