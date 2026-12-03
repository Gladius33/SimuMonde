# Native joined navigation and payroll demo

The fixture places an agent on a 30-unit walk and initializes one central
market with a seven-unit unpaid claim. Both domains start at second 29,099,
one second before the next payroll period:

```text
cargo build --locked -p simumonde-agents --features navigation,economy --bin simumonde-navigation-market
target/debug/simumonde-navigation-market init demo.joined
target/debug/simumonde-navigation-market advance demo.joined 29100
target/debug/simumonde-navigation-market status demo.joined
target/debug/simumonde-navigation-market advance demo.joined 29100
```

All successful commands emit JSON. The first advance moves the agent and
pays seven units into the worker's wallet in one committed checkpoint.
The final line returns `already-observed` with unchanged position and
payroll. Every invocation is a new process reading the same file. Each
successful advancing command accepts only the next simulation second;
repeating the current second is a no-op, not a durable command receipt.

To see an atomic rejection, pass `--close-slot 99` on the first attempt at
29,100. This attempts invalid market closure work: the process returns
nonzero with no output document. Position, time and balances are unchanged.
This option validates explicit fixture inputs; it is not a full scenario editor.

Use a new checkpoint path and only one process at a time: initialization
checks for an existing path, but it does not arbitrate concurrent writers.
This is one native navigation-and-market slice, not a general World/V1
save, social integration, legacy compatibility, or a power-loss guarantee.

Acceptance: `cargo test --locked -p simumonde-agents --features navigation,economy --test navigation_market_cli`.
