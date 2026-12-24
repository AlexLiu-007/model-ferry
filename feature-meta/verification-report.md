# REQ-003 验证报告（Dev 自验 / Handoff）

## 环境

- 分支：`feature/REQ-003`，基线 `develop @ a72850d`，BA 分配提交 `df5d940`
- 工具链：rustc/cargo 1.97.1（`stable-x86_64-pc-windows-gnu`）；构建前 `PATH` 前置 `D:\ProgramData\msys64\mingw64\bin`
- 构建缓存：`feature-REQ-003/target` 由 `code/target`（develop 的 warm 缓存，约 2.06 GB / 4905 文件）复制而来；未改 develop 的 `code/target`。首次构建因工作区路径不同重编译了本 workspace 成员与部分依赖，外部依赖命中缓存
- 隔离 PostgreSQL：17.10，`D:\ProgramData\pgsql\bin`，数据目录 `.aw/tmp/REQ-003/dev-pg/data`，端口 **55473**（避开 5432/55472），`trust` 本地认证；自验后已停止并删除
- 本机无 Docker、无 sccache/cargo-sweep（未启用，见未验证项）
- 真实库 `model-ferry`：**本轮未连接、未读写**（未加载 `.aw/local/dev.env`），Post-merge 由 QA 按 README 重建

## 提交与改动范围

| 提交 | 内容 | 文件 |
|------|------|------|
| `0aa97af` | BUG-004：构建跟踪 + 迁移后一致性校验 + 纯函数单测 | `crates/mf-store/build.rs`（新增 32 行）；`crates/mf-store/src/lib.rs`（+97/-4） |
| `a3d1d6b` | BUG-005：LF 属性统一 + 工作区 renormalize | `.gitattributes`（新增 10 行）；index 中 0001/0002 blob 与基线一致，故仅新增属性文件，工作区 43 个原 CRLF 文本文件已按属性刷新为 LF |
| `83a9160` | 迁移 0003 email | `backend/migrations/0003_admin_users_email.sql`（新增 4 行，427B，LF） |
| `35bd654` | 文档与 CI | `README.md`（+54/-1）、`backend/README.md`（+4/-1）、`CHANGELOG.md`（+3）、`.github/workflows/ci.yml`（+12） |
| 本报告提交 | feature-meta 追溯/报告/状态 | `feature-meta/{traceability,verification-report,status}.md` |

- 相对基线 `a72850d..HEAD` 无 `Cargo.toml`/`Cargo.lock` diff（0 行），无新依赖；`build.rs` 仅用 std。
- `0001`/`0002` 相对基线 diff 0 行（index blob 未变，语义与字节均未改）；新增 `0003` 不含种子/登录逻辑。
- 工作区与索引最终无 `0099_probe.sql`；新代码无解释性注释/TODO/FIXME/调试输出（build.rs 仅打印 `cargo:rerun-if-changed` 指令）。

## BUG-004 / AC-001：warm target 增量重编译与临时迁移

1. `cargo build -p mf-admin`（warm1）：日志 `Compiling mf-store v0.1.0 (…feature-REQ-003\crates\mf-store)`、`Compiling mf-admin v0.1.0 (…feature-REQ-003\backend)`，`Finished dev profile … in 12.39s`，exit 0。
2. 第二次 `cargo build -p mf-admin`（warm2）：`Finished … in 0.38s`，日志无 `Compiling mf-store`（build.rs 已执行，进入增量态）。
3. 新增 `backend/migrations/0099_probe.sql`（`SELECT 1;` + LF，无 BOM），`git status --short` 仅显示该未跟踪文件；**不 clean、不改任何 `.rs`**，执行普通 `cargo build -p mf-admin`：日志含 `Compiling mf-store`、`Compiling mf-admin`，`Finished … in 5.32s`，exit 0。
4. `mf_probe`（空库）执行 `target/debug/mf-admin.exe migrate`：exit 0；日志 `INFO mf_store: migration versions verified applied=[1, 2, 3, 99]`。`_sqlx_migrations` 查询：

```text
 version | success
---------+---------
       1 | t
       2 | t
       3 | t
      99 | t
```

5. 删除 `0099_probe.sql`，再执行普通 `cargo build -p mf-admin`：日志再次含 `Compiling mf-store`、`Compiling mf-admin`（4.99s），exit 0。新二进制对空库 `mf_probe_clean` migrate：exit 0，`applied=[1, 2, 3]`，`_sqlx_migrations` 仅 `1|t, 2|t, 3|t`，无 99。
6. 最终 `git status --short` 干净，`backend/migrations` 仅 `0001_admin_foundation.sql`、`0002_schema_comments.sql`、`0003_admin_users_email.sql`；`git ls-files` 无 0099。
7. Cargo 构建脚本输出（`target/debug/build/mf-store-*/output`）确认为当前绝对路径的目录、每个 `*.sql` 与 `build.rs` 输出 `cargo:rerun-if-changed`。

原始日志：`.aw/tmp/REQ-003/dev-logs/warm1.log`、`warm2.log`、`probe-build.log`、`probe-migrate.log`、`restore-build.log`、`clean-migrate.log`。

## BUG-004 / AC-002：迁移后一致性校验（实库级）

- 纯函数单测：`verify_migration_state_reports_applied_unknown_and_missing_versions` PASS（1 条新增，覆盖全部应用 Ok、未知高版本 Err、内嵌缺失 Err、失败记录 Err）。
- `mf_consistency_ok`：第一次 migrate exit 0，日志 `migration versions verified applied=[1, 2, 3]`；第二次 exit 0，无新增记录，三条仍 `success=t`。
- `mf_consistency_unknown`：正常迁移后插入 `version=999, success=true` 记录，再 migrate → **exit 1**：

```text
fatal: database migration verification failed: embedded versions [1, 2, 3], applied versions [1, 2, 3, 999]; database has applied migrations unknown to this binary (binary is outdated): [999]
```

  说明：sqlx 0.8.6 的 `Migrator::run` 对未知已应用版本先返回 `VersionMissing(999)`；`apply_and_verify_migrations` 对该分支继续查询 `_sqlx_migrations` 并执行版本一致性校验，因此最终错误包含内嵌版本、已应用版本列表、未知版本 999 与“binary is outdated”，而不是只透传 sqlx 信息。

- `mf_consistency_failed`：将 version 3 的 `success` 改为 `false` 后 migrate → **exit 1**，`fatal: database migration failed: migration 3 is partially applied; fix and remove row from _sqlx_migrations table`（由 sqlx dirty 检测先行失败，信息明确；未进入自定义校验）。
- `mf_consistency_missing`：删除 version 3 记录后 migrate → **exit 1**，`fatal: database migration failed: while executing migration 3: error returned from database: column "email" of relation "admin_users" already exists`（重跑 0003 被拒，非静默成功；纯函数缺失分支由单测覆盖）。
- 启动路径 TC-007：`mf_startup_bad`（含 999）以 `DB_AUTO_MIGRATE=true`、`HTTP_ADDR=127.0.0.1:18081` 启动 → 进程 10s 内自行 **exit 1**，输出同上面的 `database migration verification failed … 999`，18081 未监听。`mf_startup_ok`（空库）同样启动 → 存活，`/livez` 200、`/readyz` 200，库中 `1|t / 2|t / 3|t`。随后停止进程。

原始日志：`.aw/tmp/REQ-003/dev-logs/consistency-*.log`、`startup-bad.{out,err}`、`startup-ok.{out,err}`。

## BUG-005 / AC-003：LF 与语义不变

- `.gitattributes`：`* text=auto eol=lf`；`*.sql/*.rs/*.toml/*.md/*.yml/*.yaml/*.json/*.sh text eol=lf`；`Dockerfile text eol=lf`（根与 `backend/Dockerfile` 均命中）。
- `git check-attr text eol -- backend/migrations/000{1,2,3}*.sql`：三个均 `text: set`、`eol: lf`。
- `git ls-files --eol -- backend/migrations`：

```text
i/lf    w/lf    attr/text eol=lf      backend/migrations/0001_admin_foundation.sql
i/lf    w/lf    attr/text eol=lf      backend/migrations/0002_schema_comments.sql
i/lf    w/lf    attr/text eol=lf      backend/migrations/0003_admin_users_email.sql
```

- 工作区逐字节统计（0x0D0A 计数与孤立 CR）：0001 `CRLF=0 loneCR=0 bytes=915`；0002 `CRLF=0 loneCR=0 bytes=2908`；0003 `CRLF=0 loneCR=0 bytes=427`；均以 LF 结尾。
- 新 clone `.aw/tmp/REQ-003/eol-clone`（`git clone --no-hardlinks`，设 `core.autocrlf=true`，删除三个 `.sql` 后 `git checkout -- backend/migrations` 强制重新 checkout）：三个文件 `CRLF=0`，字节数 915/2908/427，`git ls-files --eol` 均 `i/lf w/lf`。
- `git diff --ignore-cr-at-eol a72850d..HEAD -- backend/migrations/0001… 0002…` 输出 0 行；原始 diff 亦 0 行；blob 与基线一致：0001 `239f23c631446eca26e25919ed923182228078ba`、0002 `3455806a5d3ec79d3f235f1ffeccf1fc12cc2950`；0003 在基线不存在。
- CI 行尾步骤逻辑在 clone 中用 msys bash 实跑：干净树输出 `migration files use LF line endings`（0）；向 0003 追加 CRLF 字节后 `git ls-files --eol` 显示 `w/mixed`，`git grep -IlF $'\r'` 命中文件，步骤 `exit 1`；`git checkout` 还原后回到 0。说明 `w/crlf` 与原始 CR 字节两层检查均有效。

## 迁移 0003 / AC-006：email 字段（隔离 PG）

SQL 正文（LF，4 条语句，无额外 DDL）：

```sql
ALTER TABLE public.admin_users ADD COLUMN email text NOT NULL;
ALTER TABLE public.admin_users ADD CONSTRAINT admin_users_email_shape_check CHECK (email ~ '^\S+@\S+$');
CREATE UNIQUE INDEX admin_users_email_lower_key ON public.admin_users (lower(email));
COMMENT ON COLUMN public.admin_users.email IS '管理员邮箱：原样保留输入的大小写；用于登录、通知与找回密码；唯一性比较不区分大小写';
```

1. **fresh**：空库 `mf_email_fresh` 执行 `mf-admin migrate` → exit 0，日志 `applied=[1, 2, 3]`；`_sqlx_migrations`：`1|t|admin foundation`、`2|t|schema comments`、`3|t|admin users email`。
2. **升级**：`mf_email_upgrade` 与 `mf_email_upgrade_probe` 先手工执行 LF 的 0001/0002，并按 LF 文件 SHA-384 写入 version 1/2 的 `success=true` 记录。`mf_email_upgrade_probe` 迁移前：记录仅 `1,2`，`admin_users` 的 email 列计数 **0**；`mf-admin migrate` → exit 0，日志 `applied=[1, 2, 3]`，只新增 version 3；迁移后记录 `1|t / 2|t / 3|t`，email 列计数 1、带列注释的 email 属性计数 1。`mf_email_upgrade` 的 version 1/2 checksum 与迁移前写入值一致，version 3 checksum `1a1afc36…` 与 LF 文件一致。
3. **列属性**：`information_schema.columns` → `column_name=email, data_type=text, is_nullable=NO, column_default=<none>`。
4. **索引**：`CREATE UNIQUE INDEX admin_users_email_lower_key ON public.admin_users USING btree (lower(email))`。
5. **CHECK**：`admin_users_email_shape_check` → `CHECK ((email ~ '^\S+@\S+$'::text))`。
6. **注释回读**：`管理员邮箱：原样保留输入的大小写；用于登录、通知与找回密码；唯一性比较不区分大小写`（逐字符与要求一致，UTF-8 正常）。
7. **原样回存（事务内，已回滚）**：
   - `Admin@Example.com` → 回查 `Admin@Example.com`，`exact_case_preserved=t`，`lower_matches=t`；
   - `User.Name+Tag@Sub.Example.COM` → 回查 `User.Name+Tag@Sub.Example.COM`，`exact_case_preserved=t`。
8. **负向（各自事务，ON_ERROR_STOP=1，均被数据库拒绝且未残留数据）**：

| 用例 | email 值 | 结果 |
|------|----------|------|
| 大小写不同重复（第二条） | `admin@example.com`（已有 `Admin@Example.com`） | exit 1，SQLSTATE `23505`，`admin_users_email_lower_key` |
| 精确重复（第二条） | `Admin@Example.com` | exit 1，`23505`，`admin_users_email_lower_key` |
| 空串 | `''` | exit 1，`23514`，`admin_users_email_shape_check` |
| 纯空格 | `'   '` | exit 1，`23514` |
| 前导空格 | `' Admin@Example.com'` | exit 1，`23514` |
| 内部 Tab | `E'a\tb@example.com'` | exit 1，`23514` |
| 纯 Tab | `E'\t'` | exit 1，`23514` |
| 尾随换行 | `E'a@b.example\n'` | exit 1，`23514` |
| 内部换行 | `E'a@b.example\nc'` | exit 1，`23514` |
| 无 `@` | `'admin.example.com'` | exit 1，`23514` |
| 本地部分为空 | `'@example.com'` | exit 1，`23514` |
| 域名部分为空 | `'admin@'` | exit 1，`23514` |
| NULL | `NULL` | exit 1，`23502`，not-null |
| 省略 email 列 | 未提供 | exit 1，`23502`，not-null |

9. 全部回滚后 `select count(*) from admin_users` = **0**；唯一索引、CHECK 约束、中文注释仍各存在（1/1/1）。
10. **checksum 与 LF 文件 SHA-384 逐条一致**（fresh 库 `_sqlx_migrations` vs `Get-FileHash`/SHA384 计算值）：

| version | checksum（hex） |
|---------|-----------------|
| 1 | `fd30240312765cc3ee7bcfceee881de9e40ff296eb8abbee1cde9d18431a73af129d71a7ca702ec592d751c23804f3e9` |
| 2 | `83d3ace64d739594b987b2b51e7c6ecf506a334ff1ba0a979f046042593ca5c058d4b8f9c68cba572dd500c388d5fa06` |
| 3 | `1a1afc368df217be00958010460e6d708eef17db2161192f8b3c11ffaad32339d58fc018f8a768fd3eee3a423236d4d5` |

11. **注释完整性**：表注释 3/3（`admin_sessions`、`admin_users`、`audit_logs` 均非空）；列注释 `admin_sessions 6/6`、`admin_users 9/9`（原 8 列 + email）、`audit_logs 9/9`，合计 **24/24**。

## 快速门禁（feature-REQ-003 根目录）

| 命令 | exit | 结果 |
|------|------|------|
| `cargo fmt --check` | 0 | 通过 |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | 通过，日志无 warning/error |
| `cargo build --workspace` | 0 | 通过 |
| `cargo test --workspace` | 0 | **5 passed / 0 failed**（http 2、shutdown 1、mf-store 2，其中新增 1） |
| `git diff --check` | 0 | 通过（提交前对工作区 diff 与各提交均无空白错误） |
| `git diff a72850d..HEAD -- Cargo.toml Cargo.lock '*/Cargo.toml' '*/*/Cargo.toml'` | 0 | 输出 0 行，无依赖变更 |

测试明细：

```text
backend/tests/http.rs       error_envelope_and_request_id_propagation ... ok
backend/tests/http.rs       livez_ok_and_readyz_unavailable_without_database ... ok
backend/tests/shutdown.rs   shutdown_timeout_starts_only_after_signal ... ok
mf-store src/lib.rs         tests::verify_migration_state_reports_applied_unknown_and_missing_versions ... ok  (新增)
mf-store src/lib.rs         tests::writer_and_reader_targets ... ok
```

测试预算：新增 **1** 条（上限 2；任务卡要求 1 条纯函数单测覆盖三类差异）；既有 4 条全绿。全量 `cargo test --workspace` 已在本任务卡要求下执行（28s，含编译与运行）。门禁日志：`.aw/tmp/REQ-003/dev-logs/{fmt,clippy,build,test}.log`。

## 未验证项 / 风险

1. **真实库 `model-ferry` 迁移基线重建（AC-004 / TC-005）未执行**：Dev 未连接真实库；旧库仍记录 CRLF 字节 checksum，不能直接用 LF 二进制升级。Post-merge QA 必须按 README：确认三表均 0 行 → `pg_dump -Fc` 备份 → `DROP TABLE audit_logs, admin_sessions, admin_users, _sqlx_migrations CASCADE` → `cargo clean -p mf-store` + `cargo build -p mf-admin` → migrate → 核对 1/2/3 success、checksum 与 LF 文件一致、表注释 3/3、列注释 24/24、`/readyz` 200；失败用 `pg_restore --clean --if-exists` 回滚。本分支代码/文档不自动执行破坏性 SQL。
2. **远程 Linux CI 未执行**：本机仅用 msys bash 在 clone 中实跑 CI 行尾步骤（干净树通过、注入 CRLF 后 exit 1、还原后通过）。GitHub Actions 的 Linux checkout/构建/测试与行尾步骤待推送后验证；本机没有 Docker，Dockerfile 未构建。
3. **sccache / cargo-sweep 不可用**：构建未启用 wrapper，也未运行 sweep；直接使用复制的 develop warm target。属环境缺项，不影响功能结论。
4. **“失败记录”与“缺失记录”的 DB 级错误来自 sqlx 先行失败**：`success=false` 时 sqlx 返回 dirty 错误；删除已应用 version 3 后 sqlx 重跑 DDL 因列已存在报错；两者均明确非 0（符合 TC-002 底线），但错误文案不是自定义校验文案；自定义 `verify_migration_state` 的 failed/missing 分支由纯函数单测覆盖。
5. **下游 REQ-004 注意**：唯一索引是表达式索引 `lower(email)`，`ON CONFLICT (email)` 不会匹配它；登录/注册需以 `lower(email)=lower($1)` 查询并处理 `admin_users_email_lower_key` 冲突（或使用匹配的推断目标），应用层仍需做完整邮箱格式校验。`CHECK` 仅保证 `^\S+@\S+$` 基本形状（本地/域名非空、无任何空白）。本 REQ 未写种子、登录、通知或找回密码逻辑，既有种子 SQL 若插入 `admin_users` 必须补 email（本分支无种子文件）。
6. **PostgreSQL `\S` 语义**：已在 PG 17.10 实测空格、前导空格、Tab、纯 Tab、尾随/内部换行、空串、缺 `@`、空本地/域名均被 `admin_users_email_shape_check` 拒绝；其他 Unicode 空白字符未逐一测试，按 ARE `\S` 属于空白类应同样拒绝。

## Handoff

- 状态：**开发完成（待 QA Pre-merge）**；未 push、未 merge、未改 BA 文档与状态、未触碰其他 worktree、未运行 msg/watch/claim。
- 分支 HEAD：实现提交 `0aa97af` → `a3d1d6b` → `83a9160` → `35bd654` → feature-meta 记录提交（以 `git log -1` 为准）。
- 必读入口：`crates/mf-store/build.rs`、`crates/mf-store/src/lib.rs`（`StoreError::MigrationVerification`、`run_migrations`、`apply_and_verify_migrations`、`verify_migration_state` 及单测）、`backend/migrations/0003_admin_users_email.sql`、`.gitattributes`、`.github/workflows/ci.yml`、`README.md`「迁移」节、`backend/README.md`、`CHANGELOG.md`、`feature-meta/traceability.md`。
- 建议 QA Pre-merge 复核：TC-001（warm target + 临时 0099 重编译/还原，务必再次确认最终无 0099）、TC-002（正常/未知 999/失败/缺失）、TC-003（clone 字节与语义 diff）、TC-004（fresh/升级 + 原样大小写 + 大小写不敏感唯一 + 空白/Tab/换行/NULL 拒绝 + 注释 24/24）、TC-006（门禁与文档/CI 静态核对）、TC-007（启动路径 fail-fast）。
- Post-merge QA：TC-005 真实库备份后重建（AC-004），并推送后观察远程 Linux CI 行尾步骤及完整门禁。
- 环境清理：隔离 PG 已 `pg_ctl stop -m fast`，`.aw/tmp/REQ-003/dev-pg` 已删除；无残留 `mf-admin`/临时 postgres 进程。保留了 `.aw/tmp/REQ-003/dev-logs`（日志证据）与 `.aw/tmp/REQ-003/eol-clone`（clone 验证产物），均在 `.aw/tmp` 未入库；`feature-REQ-003/target` 为 gitignore 的本地构建缓存，可保留供 QA 复用或回收 worktree 时一并删除。
