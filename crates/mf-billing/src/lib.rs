//! `mf-billing`：ModelFerry 纯函数计费库（无 IO / 无时钟 / 无随机 / 无浮点）。
//!
//! 模块：
//! - [`model`]：UsageDoc / Meta / GatewayContext / Charge / ChargeLine / FxSnapshot / PriceError 等模型
//! - [`mapping`]：用量映射编译为 AST 与求值
//! - [`merge`]：流式 usage 合并（last_non_null / sum）
//! - [`dimension`]、[`tier`]、[`schedule`]：维度/档位/时段
//! - [`fx`]：逐行汇率换算
//! - [`price`]：定价主流程
//! - [`ledger`]：reserve/commit/refund 账本计划
//! - [`snapshot`]：CompiledPriceBook 编译/校验

pub mod dimension;
pub mod fx;
pub mod ledger;
pub mod mapping;
pub mod merge;
pub mod model;
pub mod price;
mod rational;
pub mod schedule;
pub mod snapshot;
pub mod tier;

pub use dimension::{
    compile_dimensions, Dimension, DimensionMode, DimensionOverrides, DimensionSpec,
};
pub use fx::{resolve_rate, ResolvedRate};
pub use ledger::plan_ledger;
pub use mapping::{compile_mapping, eval_micro, CompileError, CompiledExpr, CompiledPath};
pub use merge::{merge_stream_usage, MergeStrategy};
pub use model::{
    Charge, ChargeFlags, ChargeLine, FxRate, FxSnapshot, FxSummary, GatewayContext, HolidaySet,
    LedgerEntry, LedgerKind, LedgerOutcome, LedgerPlan, Meta, PriceError, Rate, UsageDoc,
};
pub use price::{price, PriceInput};
pub use schedule::{compile_schedule, match_schedule, AppliesTo, CompiledSchedule, ScheduleMatch};
pub use snapshot::{
    compile_price_book, CompiledCostMapping, CompiledItem, CompiledPriceBook, CostMode,
    PriceBookConfig, PriceItemConfig,
};
pub use tier::{compile_tier_scheme, CompiledTierScheme, ConditionAtom, ConditionOp};
