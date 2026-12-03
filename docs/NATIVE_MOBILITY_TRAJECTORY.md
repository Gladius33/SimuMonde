# Render a local navigation trajectory

The standalone Python consumer turns the native V1 observation stream into a
self-contained SVG. It does not import simulation internals or need a browser,
server, third-party packages, or network access.

```sh
cargo build --locked -p simumonde-agents --features navigation --bin simumonde-mobility
target/debug/simumonde-mobility frames 24 > mobility.frames
python3 scripts/render-navigation-trajectory.py mobility.frames trajectory.svg
```

Open `trajectory.svg` locally. Hollow and filled circles are start and end,
and the legend identifies each agent. A gap in observations breaks its line.
Use `--agent ID` repeatedly to select up to 24 IDs when rendering a larger
population. Use `-` for stdin or stdout. The tool validates the whole
bounded stream before publishing SVG; bad input leaves an existing destination
unchanged. Resource limits are 16 MiB per stream, 10,000 frames, and 100,000
rendered points.

To run the integration test against the actual native executable:

```sh
SIMUMONDE_MOBILITY_BIN=target/debug/simumonde-mobility \
  python3 scripts/tests/test_render_navigation_trajectory.py
```

This reports observations only. It does not mutate the simulation, restore
saved state, or establish parity with the historical world renderer.
