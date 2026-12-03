# Native Rust navigation in Chromium

This acceptance fixture drives the native Rust navigation HTTP service
through a real Chromium document. It is not a product UI or a historical
JavaScript parity check. It requires Python 3 and a local Chromium or
Chrome Headless Shell binary; it does not fetch anything from the Internet.

```text
cargo build --locked --release -p simumonde-agents --features navigation --bins
python3 scripts/verify-native-navigation-browser.py --browser /path/to/chrome-headless-shell --bin-dir target/release
```

The Python harness starts two disposable loopback listeners: a fixture
server for the HTML document and the native Rust navigation service.
The fixture accepts only its exact loopback Host and, if present, its
own Origin. It forwards only the body and required media type to the
Rust service, which keeps its original strict HTTP boundary. The harness
does not configure CORS or change the native binary.

The browser decodes the Rust observation frame, submits a real motion
command, and displays the returned tick and coordinates in the DOM.
The harness stops the Rust process and opens the same checkpoint in a
new process. A fresh browser profile verifies that replay returns the
same result without moving the agent again, a changed request receives
409, and the checkpoint bytes do not change. Both profiles and the
checkpoint live in a temporary directory.
