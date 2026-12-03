# Functional iterations 242–253

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 242–244 | [108](https://github.com/Gladius33/SimuMonde/pull/108) | [47085305065](https://github.com/Gladius33/SimuMonde/actions/runs/47085305065) | `3aaee5fc8d061ccc5edb6e8c8e81520f02fda502` |
| 245–247 | [110](https://github.com/Gladius33/SimuMonde/pull/110) | [47085915360](https://github.com/Gladius33/SimuMonde/actions/runs/47085915360) | `6fe971a64c57b8a53b475e1cf979975b9164f233` |
| 248–250 | [111](https://github.com/Gladius33/SimuMonde/pull/111) | [47086592260](https://github.com/Gladius33/SimuMonde/actions/runs/47086592260) | `6bdba23ad15d0bed6be4e2f7f69e45dd1e1baf89` |
| 251–253 | [112](https://github.com/Gladius33/SimuMonde/pull/112) | [47087442334](https://github.com/Gladius33/SimuMonde/actions/runs/47087442334) | `0fcee0d66c32392fc3af6c83e542969f0ff73e98` |

[Rust main CI 47091956311](https://github.com/Gladius33/SimuMonde/actions/runs/47091956311):
260 all-feature workspace tests per OS (Linux, Windows, macOS), excluding
isolated profile reruns.

A native navigation session commits real scheduled movement, clock debt and
command receipts together; a new CLI process verifies that replay does not
move the agents again. A versioned frame stream has an offline SVG consumer.
The CPU-only restart benchmark is navigation only, not a World model.

A bounded native market can be persisted and resumed. A validated projection
of legacy JSON v3 provides a measured continuation for an imported market,
not parsing or restoring an entire legacy World. Cases 222 and 224 gain
partial household evidence for the bond column and meetings respectively.
Inventory: 9 verified, 99 partial, 212 unassessed. The archived JavaScript
browser baseline remains 24/24; there is still no equivalent Rust browser
qualification or V1 delivery. This superseding registry is not an iteration.
