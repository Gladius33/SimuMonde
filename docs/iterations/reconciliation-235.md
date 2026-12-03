# Functional iterations 230–235 and reference browser baseline

| Iterations | Pull request | Qualified PR CI | Integrated commit |
| ---: | ---: | ---: | --- |
| 230–232 | [102](https://github.com/Gladius33/SimuMonde/pull/102) | [47082360346](https://github.com/Gladius33/SimuMonde/actions/runs/47082360346) | `5fd651dc44be7fe654f73c42cfa25523561f171f` |
| 233–235 | [104](https://github.com/Gladius33/SimuMonde/pull/104) | [47083103755](https://github.com/Gladius33/SimuMonde/actions/runs/47083103755) | `b26cb0a1c07e7ea16e643c7b11a28dd1d4587aa3` |

[Rust main CI 47083565194](https://github.com/Gladius33/SimuMonde/actions/runs/47083565194):
230 all-feature workspace tests per OS (Linux, Windows, macOS); isolated
profile reruns excluded. The real clock executables pass the native local
and HTTP acceptance with process restart. A repeatable clock bundle was
made and re-tested from extracted binaries on Linux; this only qualifies
packaging the same executable bytes, not bit-identical compiler builds across OSes.

The typed navigation checkpoint continues scheduled mobility when restored into
a compatible layout, but is not a full simulation checkpoint. The market
closure/payroll and staff-reassignment contracts provide native evidence,
not a complete historical economy cycle. Rows 197 and 198 are partial:
direct reassignment and accounting boundaries are observed, but not the
full World. Inventory: 9 verified, 97 partial, 214 unassessed.

## Historical JavaScript browser baseline (not Rust)

On 2026-12-03, the SHA-256-verified V0.4.126 archive ran under Chrome for
Testing Headless Shell 158.0.8127.107 on Linux through its real loopback
collector. The two suites returned 17/17 interface and 7/7 authoritative
checks, with zero failures and distinct reported cases. Report SHA-256:

- Interface: `0469ef1e9b64e6e7b60a4314ec468d6706e46f08cfae8507d43ea5e266c3eaef`
- Authoritative: `54815781d10f76a3e45e20703de9aa6d0dc97b74b16bee02da90f6d7d180a706`

Neither the private archive nor the raw reports are committed. The result
qualifies a migration baseline, not a Rust/browser result, Brave on a user
desktop, an equivalent UI, or a V1 delivery.
