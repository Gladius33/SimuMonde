# Native clock release acceptance

From the repository root in a Rust 1.100.1 environment, run:

```text
cargo test --locked --release -p simumonde-core --test clock_release_acceptance
```

The acceptance target invokes the real local CLI, loopback HTTP server, and
loopback HTTP client against the same temporary checkpoint. It verifies that
a dated scripted advance and pause can be read and replayed over HTTP, a new
advance is retained through a server restart, a conflicting receipt is rejected,
and the offline CLI can read and replay the final state. The fixture date is
part of the receipt keys, not a dependency on the system clock. To test
already built executables, set `SIMUMONDE_CLOCK_BIN_DIR` to their directory;
the target uses that directory instead of Cargo's executables.

The target needs IPv4 loopback and a local temporary filesystem with hard-link
support. It uses no external service and does not qualify whole-world state,
legacy HTTP compatibility, or persistence after sudden power loss.
