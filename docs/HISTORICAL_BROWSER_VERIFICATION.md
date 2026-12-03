# Historical JavaScript browser verification

On a POSIX host with Python 3.9+, Node.js on PATH, and a local
Chromium-compatible browser or Chromium Headless Shell, run:

```sh
python3 scripts/verify-reference-browser.py \
  --archive /private/path/SimuMonde-v0.4.126.zip \
  --chromium /path/to/chrome-headless-shell
```

The archive is private and must stay outside the Git checkout. The runner
checks its SHA-256, extracts bounded regular files into a temporary directory,
and starts the historical collector on IPv4 loopback with a fresh token. It
runs each page in a separate temporary browser profile and checks 17 browser
results and 7 authority results. Any missing, duplicate, malformed or failed
row is a nonzero exit. Child processes and temporary files are cleaned up.
Default timeout: 120 seconds per collector startup or suite. Chromium's
sandbox remains enabled.

The result qualifies the historical JavaScript reference on the browser used.
It does **not** establish Rust browser parity, Rust backend parity, or a full
SimuMonde release.
