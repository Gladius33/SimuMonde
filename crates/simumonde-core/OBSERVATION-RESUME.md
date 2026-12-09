# Resume a read-only observation after restart

Build offline with `cargo build --offline -p simumonde-core --bin simumonde-observer`.
Use independently extracted `SMRFRM01` frames in committed revision order, one
frame per file. For example, with `simumonde-observer` on your path:

```sh
simumonde-observer archive 9 1000 2 30 before.frame > start.history
simumonde-observer resume start.history > start.replica
simumonde-observer archive 9 1000 2 30 before.frame 42 after.frame > recent.history
simumonde-observer resume recent.history start.replica > recent.replica
```

Check exit status before keeping each output. Use distinct output paths; shell
redirection can truncate its own inputs independently of the observer. Status
is on stderr, binary receiver state on stdout. A retained revision with changed
content is rejected. An evicted base or newer epoch can require a full frame.
This is an offline projection, not an authoritative world save, network
protocol, or authentication mechanism.
