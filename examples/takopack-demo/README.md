<!--
SPDX-FileCopyrightText: (C) 2026 Institute of Software, Chinese Academy of Sciences (ISCAS)
SPDX-FileCopyrightText: (C) 2026 openRuyi Project Contributors
SPDX-FileContributor: Zephyr Du <zhonghang.or@isrc.iscas.ac.cn>

SPDX-License-Identifier: MulanPSL-2.0
-->

# TakoPack → RuyiPack generated examples

These files were produced by `scripts/takopack-demo` from online sources and
are kept for direct review. Each directory contains:

- `*.toml`: RuyiPack authoring input generated from TakoPack's canonical output
- `*.spec`: the SPEC rendered by `ruyipack gen --apply --offline`

| Directory | Source | Authoring TOML | Generated SPEC |
| --- | --- | --- | --- |
| `serde/` | crates.io `serde@1.0.228` | `rust-serde-1.toml` | `rust-serde-1.spec` |
| `itoa/` | crates.io `itoa@1.0.17` | `rust-itoa-1.toml` | `rust-itoa-1.spec` |
| `requests/` | PyPI `requests@2.32.3` | `python-requests.toml` | `python-requests.spec` |
| `packaging/` | PyPI `packaging@24.2` | `python-packaging.toml` | `python-packaging.spec` |

`serde` and `itoa` exercise crate provider generation, including feature
subpackages and `%global` definitions. `requests` and `packaging` exercise the
`pyproject` build system, `%python_provide`, and `%generate_buildrequires`.

To reproduce or regenerate:

```sh
cargo build
RUYIPACK="$PWD/target/debug/ruyipack" scripts/takopack-demo /tmp/ruyipack-tako-demo
```

See [the demo guide](../../docs/takopack-demo.zh-CN.md) for the mapping,
limitations, and the pinned TakoPack dev revision.
