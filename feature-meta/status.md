# REQ-003 状态

- 需求：REQ-003 迁移嵌入构建与行尾一致性修复（BUG-004/005）+ 管理账号 email 字段
- 分支：feature/REQ-003
- 状态：开发完成（待 QA Pre-merge）
- 更新：2026-12-24
- 说明：实现提交 `0aa97af`（BUG-004：`crates/mf-store/build.rs` + 迁移后版本一致性校验与纯函数单测）、`a3d1d6b`（BUG-005：`.gitattributes` LF 归一化）、`83a9160`（迁移 `0003_admin_users_email.sql`）、`35bd654`（README/backend README/CHANGELOG/CI 行尾检查）；本文件所在提交更新 feature-meta。本地门禁 fmt/clippy/build/test 全 PASS（5 条：既有 4 + 新增 1）；隔离 PG 17.10（端口 55473）验证 TC-001/002/003/004/006/007 通过：新增临时 0099 迁移仅需普通构建即重编译 `mf-store` 并应用 version 99，删除后还原为 1/2/3；未知版本 999、失败记录、缺失记录、启动 auto-migrate 路径均 fail-fast；`email text NOT NULL`、原样保留大小写、`lower(email)` 唯一、`^\S+@\S+$` 拒绝空白/Tab/换行/缺 `@`、中文注释、fresh 与升级路径均成功，表注释 3/3、列注释 24/24。未验证/待办：真实库 `model-ferry` 仍为旧 CRLF checksum 基线，Dev 未触碰，Post-merge QA 按 README 备份后重建（AC-004/TC-005）；远程 Linux CI、Docker、sccache/cargo-sweep 本机不可用，未验证。
