# Chromium acceptance for native navigation and payroll

This fixture is not a product UI or a site. It runs only on IPv4 loopback
and drives the existing receipt-bearing **Rust** CLI. Requires Python 3
and an installed local Chromium or Chrome Headless Shell binary.

```text
cargo build --locked --release -p simumonde-agents --features navigation,economy --bin simumonde-navigation-market
python3 scripts/verify-native-navigation-market-browser.py --browser /path/to/chrome-headless-shell --bin-dir target/release
```

The Python fixture bridge serves a static page, allows only two local
paths for state/commands, and dispatches a fixed table of test operations.
Each operation starts a separate Rust CLI process over the same file.
No production server, static frontend deployment, external requests or
browser sandbox setting is added.

The first browser view verifies the same committed second (29,100) both
moves agent 1 and pays seven units. The next command moves the agent
again at 29,101 without paying again. A new browser profile and restarted
fixture bridge then request the old 29,100 receipt. The DOM shows the old
seven-unit result alongside the later unchanged position and wallet. The
test also checks HTTP 409 for conflicting input, two retained receipts,
and byte-for-byte unchanged checkpoint state.

This is one joined native browser scenario. It does not qualify historic
JavaScript rendering, full World state, portability to other browser
engines or a V1 release.
