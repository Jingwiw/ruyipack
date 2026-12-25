<!--
SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)
SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors
SPDX-FileContributor: Zephyr Du <zhonghang.or@isrc.iscas.ac.cn>

SPDX-License-Identifier: MulanPSL-2.0
-->

# TakoPack 接入演示：在线 Source → authoring TOML → RPM SPEC

本演示把 TakoPack 的 `takopack-rust` / `takopack-python` 前端接到 RuyiPack：
TakoPack 负责从 crates.io 或 PyPI 下载并解析上游元数据，RuyiPack 将
`takopack_core::Output` 转换成 authoring TOML，再由 RuyiPack 自己的渲染器和
静态检查生成 SPEC。SPEC 不依赖 TakoPack 的二进制 crate 中的私有 RPM 渲染代码。

## 运行

构建 RuyiPack 后运行脚本（脚本会为演示工作区隔离一个临时 Git 身份）：

```sh
cargo build
RUYIPACK="$PWD/target/debug/ruyipack" \
  scripts/takopack-demo /tmp/ruyipack-tako-demo
```

脚本会在空目录中初始化工作区，并依次执行四个包的完整闭环：

```sh
ruyipack init .
ruyipack new serde --from-crate serde@1.0.228
ruyipack gen serde --apply --offline

ruyipack new itoa --from-crate itoa@1.0.17
ruyipack gen itoa --apply --offline

ruyipack new requests --from-pypi requests@2.32.3
ruyipack gen requests --apply --offline

ruyipack new packaging --from-pypi packaging@24.2
ruyipack gen packaging --apply --offline
```

`--from-crate` / `--from-pypi` 的输入形式是 `NAME` 或 `NAME@VERSION`。它们
必须创建新的 WORK，需要网络访问；TakoPack 下载源包后，RuyiPack 把源 URL 和
SHA-256 写入生成的 TOML，因此随后的 `gen --offline` 可以从已确定的事实生成
SPEC。生成的目录结构例如：

```text
work/serde/rust-serde-1.toml
work/serde/recipe/SPECS/rust-serde-1/rust-serde-1.spec
work/requests/python-requests.toml
work/requests/recipe/SPECS/python-requests/python-requests.spec
```

不想运行脚本时，可以直接查看仓库中保留的生成结果：
[examples/takopack-demo](../examples/takopack-demo/README.md)。其中有
`serde`、`itoa`、`requests`、`packaging` 四组 authoring TOML 与对应 SPEC。

## 映射了什么

| TakoPack `Output` | RuyiPack authoring TOML |
| --- | --- |
| 包名、版本、Summary、License、URL、VCS、description | `[package]` / `[package.vcs]` |
| Source artifact URL 与 SHA-256 | `[sources.0]` |
| crates.io 依赖、feature 闭包 | `requires`、feature 子包、`provides` |
| Rust 包命名兼容规则、feature 摘要 | Rust 子包名和 `[spec.globals]` |
| PyPI 包名与 `pypi_name` 差异 | `[spec.globals]`、BuildOption |
| Rust / PyPI 构建约定 | `build.system = "rustcrates"` / `"pyproject"` |
| Python `%python_provide`、`%generate_buildrequires` | `package.statements`、`build.stages.generate_buildrequires` |

为了能表达上述结果，本次演示扩展了 RuyiPack 的 authoring 子集：

- `[spec.globals]`：受校验的 `%global` 定义；
- `[package] statements`：描述在 `Provides` 之后的纯顶层宏调用（目前只支持
  不带花括号的简单调用，例如 `%python_provide`）；
- `build.stages.generate_buildrequires`：`%generate_buildrequires` 段；
- `profiles/openruyi/buildsystems/` 增加 `rustcrates.toml` 与 `pyproject.toml`。

生成的 SPEC 仍经过 RuyiPack 的解析、字段回读和静态 admission，而不是原样复制
TakoPack 的私有渲染结果。

## 已知边界

- **固定 TakoPack dev 提交**：依赖固定在 `b243949`。更晚的 dev 提交
  （包括当前 `7241d59`）在 workspace 依赖中同时使用 `workspace = true` 与
  `default-features = false`，RuyiPack 固定的 Cargo 1.98.1 会拒绝加载；需要
  TakoPack 修正这些 manifest，或提升 RuyiPack 的 Cargo 版本。
- **RPM 策略尚需上游化**：Rust 兼容版本、feature 合并与依赖能力映射目前由
  RuyiPack 适配层镜像自 TakoPack dev 的私有 `rpm` 模块；长期应由 TakoPack
  提供公共的命名/渲染策略 API，避免两处漂移。
- **只支持在线 crates.io 与 PyPI**：本地路径、Git 依赖以及非 crates.io
  依赖会明确报错，不会静默丢弃；PyPI 前端目前不提供运行时依赖图。
- **导入是一次性快照**：不更新已有 WORK，也不会随上游版本自动同步；后续使用
  RuyiPack 的 `edit` / `check` 流程维护。
- **不等于构建成功**：演示只验证在线 Source → TOML → SPEC；尚未在本流程中运行
  Mock 构建。静态检查可能提示 `pkgconfig(python3)` 等富依赖需要人工确认，这是
  RuyiPack 静态分析的现有边界，不是 SPEC 渲染失败。
