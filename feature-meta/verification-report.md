# REQ-002 验证报告

## 环境

- 分支：`feature/REQ-002`，基线 `develop @ f52ee72`，BA 分配提交 `a2ac334`
- 工具链：rustc/cargo 1.97.1（本机默认 `stable-x86_64-pc-windows-gnu`）；构建前将 `D:\ProgramData\msys64\mingw64\bin` 置于 PATH 最前（沿用 REQ-001 环境注记）
- 隔离 PostgreSQL：17.10，`D:\ProgramData\pgsql\bin`，数据目录 `.aw/tmp/REQ-002/dev-pg`，端口 55452（避开 5432/55432/55442）；trust 认证，无密码
- 无 Docker、无 sccache/cargo-sweep（未验证项）
- 真实本地库 `model-ferry`：仅从 `.aw/local/dev.env` 注入凭据做一次**只读**查询，未执行 0002、未写入

## 改动范围

| 文件 | 变更 |
|------|------|
| `backend/migrations/0002_schema_comments.sql` | 新增；仅 28 行 `COMMENT ON TABLE`（3）/ `COMMENT ON COLUMN`（23），覆盖 `admin_users` 8 列、`admin_sessions` 6 列、`audit_logs` 9 列 |
| `backend/README.md` | 新增「Schema 注释约定」小节（与 ADR-001 §11.4 一致） |
| `CHANGELOG.md` | Unreleased/Added 新增两条记录 |
| `feature-meta/*`、`CHANGELOG.md` | 本报告、追溯矩阵、status |

- `backend/migrations/0001_admin_foundation.sql` **未修改**：`git diff --exit-code f52ee72 -- ...` exit 0；blob `239f23c631446eca26e25919ed923182228078ba` 与基线一致（checksum 不变）
- 无 Rust 源码改动、无依赖变更（`Cargo.toml`/`Cargo.lock` 无 diff）、无新增测试

## 快速门禁（feature-REQ-002 根目录）

| 命令 | exit | 结果 |
|------|------|------|
| `cargo build -p mf-admin` | 0 | 通过（重建二进制以嵌入 0002，耗时约 1m13s） |
| `cargo fmt --check` | 0 | 通过，无格式差异 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过，无 warning |
| `cargo test --workspace` | 0 | **4 passed / 0 failed**（http 2、shutdown 1、mf-store 1） |
| `git diff --check` | 0 | 通过 |

静态核对：0002 中非空且非 `COMMENT ON TABLE/COLUMN` 的行数为 0；无重复注释目标、无 TODO/FIXME/占位符；新文件无解释性注释/调试输出。

## 隔离临时库自验（PG 17.10 @ 127.0.0.1:55452）

1. 空库 `mf_fresh` 执行 `mf-admin migrate`：**exit 0**，日志 `migrations applied`。

```text
version | description     | success | checksum(hex,前16)
1       | admin foundation| t       | a30faa35571c8cb5
2       | schema comments | t       | 83d3ace64d739594
```

2. 表注释（`obj_description`，3/3 非空且含中文）：

```text
admin_sessions | 管理后台登录会话，用于令牌刷新、注销与登录审计
admin_users    | 平台管理员账号，保存管理后台登录账号及其角色与状态
audit_logs     | 管理端操作审计日志，记录操作者、动作、对象与请求详情
```

3. 列注释完整性（`pg_attribute` + `col_description`）：

```text
   table_name   | columns | missing
 admin_sessions |       6 |       0
 admin_users    |       8 |       0
 audit_logs     |       9 |       0
 合计           |      23 |       0
```

- NULL/空白注释明细：0 行；非中文或占位符（TODO/TBD/FIXME/待补充/占位/placeholder）：0 行。
- 23 条列注释已全部打印并人工阅读：`password_hash`（Argon2 哈希、不存明文）、`role`（默认 admin）、`status`（active/disabled）、`expires_at`（为空表示未设置）、`revoked_at`（为空表示未撤销）、`detail`（JSONB、默认 `{}`）、`request_id`（关联请求 ID）、各时间戳（创建/更新时间、带时区）语义与列一致。

4. 幂等：psql 直接执行 `0002_schema_comments.sql` 两次均 exit 0；对已迁移库重复 `mf-admin migrate` exit 0，迁移记录数仍为 2。重复执行后注释缺失计数仍为 0。
5. 升级路径模拟（未触碰真实库）：`mf_upgrade` 先 migrate 建立真实 sqlx 记录，再删除 version=2 记录后重新 `mf-admin migrate` → **exit 0**，0001 checksum 与升级前一致，版本 1/2 均 `success=t`，三表 missing 均 0。真实“已应用 0001 克隆库”升级由 QA TC-001 执行。
6. 真实库只读核对：`_sqlx_migrations` 仅 `1 | admin foundation | t`；三表表注释 0、列 23、缺注释 23 —— 符合“0002 尚未应用到真实库”的现状，本 REQ 未对真实库做任何写入。

## 未验证项 / 风险

- **真实克隆库升级**（QA TC-001）：Dev 未对真实库做升级实验；已用隔离库验证 0002 可单独在 0001 schema 上成功执行（幂等），且 sqlx 记录机制未变。
- **Docker 构建、远程 CI、Linux 环境**：本机无 Docker/远程 CI，未执行。
- **sccache / cargo-sweep**：本机未安装，构建未启用缓存 wrapper（环境缺项，不阻塞）。
- **注释语义**：已逐条人工阅读，最终中文表述由 QA/人工复核。
- 无已知功能风险：0002 仅修改数据库对象注释元数据，不改表结构/数据/索引。

## Handoff

- 交付：REQ-002 数据库表/列注释补充 + Schema 注释规范；代码与文档已小步提交至 `feature/REQ-002`（未 push/merge，未改 BA）。
- 分支 HEAD 以 `git log -1` 为准；实现提交 `fb5e4a4`（迁移）、`55c9454`（README + CHANGELOG），feature-meta 记录提交紧随其后。
- 快速门禁：build/fmt/clippy/test 全 PASS，4 条既有测试全绿；新增测试 0（符合 D3）。
- 待 QA：TC-001 克隆真实库升级（0001 checksum 不变、0002 success）、TC-002 缺失计数 0 + `\d+` 语义抽查、TC-003 幂等与 `DB_AUTO_MIGRATE=false`、TC-004 门禁复跑、TC-005 文档静态核对。
- 必读入口：`backend/migrations/0002_schema_comments.sql`、`backend/README.md`（Schema 注释约定）、`CHANGELOG.md`、本文件、`traceability.md`。
- 临时 PG 已停止并删除（`.aw/tmp/REQ-002/dev-pg`），无残留 `mf-admin`/postgres 进程。
