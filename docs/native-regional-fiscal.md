# Offline regional fiscal scenario

Build the bounded native demonstration from the repository root:

```sh
cargo build --locked -p simumonde-agents --features economy,navigation --bin simumonde-regional-fiscal
cli=target/debug/simumonde-regional-fiscal
"$cli" init regional.sim
"$cli" status regional.sim
"$cli" advance regional.sim 86399
"$cli" split regional.sim day-one.sim 86400
"$cli" status day-one.sim
```

On Windows use the compiled `simumonde-regional-fiscal.exe` with the same commands and arguments. Run commands in a directory you control; choose unused names for `init` and `split`. Creating a new file requires a local filesystem that supports hard links. `advance` changes the given checkpoint in place only after a valid nondeferred operation; `split` leaves its source untouched and refuses existing outputs.

The scenario begins at simulation second 86100, with an operating Farm, Clinic, and Central Market and no East Market. Before the day boundary, advancing to 86399 only records the observation. At 86400, essential appropriations renew. The treasury funds Farm and Clinic arrears by 4 and 5, respectively. Farm wages fill the shared wallet, so Clinic retains its 5 cash and the original claim. Central Market pays 4 to the second wallet and buys 10 food from Farm. The levy collects 2, leaving treasury 123. A repeated observation at 86400 performs no further payments; 86700 is the next period. Supply, payroll and ledger activity are real native engine transitions. All output is deterministic JSON for inspection.

This is one synthetic native fiscal and market slice. It does not import historical World saves, change route or staffing policy, expose HTTP, or guarantee power-loss recovery. Use a single writer per checkpoint.
