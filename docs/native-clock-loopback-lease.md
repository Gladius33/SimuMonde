# Cooperating native clock writers on loopback

Each accepted local HTTP mutation acquires the native private-directory
writer lease before opening the current authoritative clock. The service
does not retain an old working copy between requests. Read-only status
reads one published snapshot, even while the lease is busy. Multiple
cooperating owners of the same directory therefore do not overwrite
each other's accepted state or retained receipts.

During contention the service remains alive and replies with HTTP 423 and
the explicit error `clock_writer_busy`. The client returns failure without
retrying. That result means the attempted command was not applied. An
actual storage failure during a write attempt still requires the separate
[stop-and-inspect recovery](native-clock-storage-restart.md).

Use a private local directory on a filesystem with reliable advisory locks.
This does not defend against an uncooperative writer, guarantee power-loss
recovery, extend the receipt retention window, or imply compatibility with
the old World HTTP API. The service binds only to IPv4 loopback; do not
expose or forward it as a remotely accessible service.

## Accept the extracted clock-only package

With Python 3 and the expected SHA-256 obtained independently from the
received copy:

```text
python3 scripts/verify-native-clock-package.py path/to/simumonde-native-clock-target.tar --expected-sha256 EXPECTED_SHA256
```

This stages only the three clock executables in a private temporary directory.
It proves two simultaneously live loopback owners and a native CLI process
see the same publication, then checks three retained receipts after restart,
a conflicting retry without mutation and exact equivalence with a sequential
CLI run. An extracted package does not need agents, mobility, an economic
module or a renderer. The same binaries are packaged twice on each CI host to
check archive reproducibility, not cross-host binary reproducibility. A digest
is not a signature; do not run a package from an untrusted source.
