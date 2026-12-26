# mf-billing

ModelFerry 共享纯函数计费引擎：无 IO、无系统时钟、无随机数、无浮点（依赖仅 `serde`/`serde_json`/`chrono`/`chrono-tz`/`thiserror`）。

## 公开 API

- `compile_mapping(config) -> Result<CompiledExpr, CompileError>`：映射编译/校验（简写路径或 `{sources,array,scale_num,scale_den,clamp_min,constant,optional}`）；`optional: true` 的来源/顶层表达式路径缺失按 0 计且不记 `mapping_miss`。
- `merge_stream_usage(strategy, docs) -> Value`：流式 usage 合并（`LastNonNull` 默认 / `Sum`）。
- `price(&PriceInput) -> Result<Charge, PriceError>`：取值 → 维度 → 档位 → 时段 → 行金额（i128 有理数）→ 行级 FX → 汇总。
- `plan_ledger(reserve_micro, charge_micro, outcome, request_id) -> Result<LedgerPlan, PriceError>`：reserve/commit/refund 金额与幂等键。
- `compile_price_book(&PriceBookConfig) -> Result<CompiledPriceBook, PriceError>`：从配置结构编译/校验不可变价格表快照（供网关/worker/试算复用）。
- `compile_tier_scheme` / `compile_schedule` / `resolve_rate` / `FxRate::new` 等辅助函数与模型类型。

## 约定

- 金额/数量全整数 micro（`1e-6`），中间 `i128` 有理数；行级 `round_half_up`；`Charge` 总额恒等于 Σ 明细行。
- 汇率 `Rate` 为定点 1e10（对应 `numeric(20,10)`），JSON 序列化为十进制字符串（如 `"7.1000000000"`）；金额/数量为整数 micro。
- 时段生效倍率 `applies_to` 默认 `both`（售价与成本同时作用）；分组倍率只作用售价行；成本按市场汇率折算（不加价）。
- `ChargeLine.context` 从 `UsageDoc.meta` 原样复制。
- 测试：`cargo test -p mf-billing`（`tests/fixtures/*.json` 金标准 + `tests/engine.rs` + `tests/properties.rs`）。
