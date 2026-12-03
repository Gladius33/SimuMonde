# Historical L0 gameplay meters

The dependency-free simumonde-legacy-needs library advances the historical
0–100 hunger and energy numbers on a supplied simulation clock. It does
not model the body, diseases, care, or any part of P01. It has no agents,
navigation, social, economy or clock-runtime dependency.

The standalone LegacyNeeds owner accepts initial values, applies a
reported at-destination rest state, and exposes a typed checkpoint with
the timestamp and fractional rounding state. A consumer that already
owns a shared clock uses GameplayMeters::advance_elapsed with the capped
elapsed interval. Both approaches use the same historical rules.

~~~sh
cargo test --locked -p simumonde-legacy-needs
cargo test --locked -p simumonde-agents --no-default-features --features physiology --test reference_needs
cargo tree --locked -p simumonde-agents --no-default-features
cargo tree --locked -p simumonde-agents --no-default-features --features social
~~~

Existing agents callers keep using advance_needs and the same public
ActivityContext/NeedsDelta/NeedsError. The legacy gameplay module is
built only through the already existing physiology compatibility feature
(or legacy-full). The feature name is historical, not a claim about the
meter. Social-only uses its own accumulator and does not pull this crate.

The archive trace test checks the exact float32 remainders and integral
gameplay deltas across an in-memory checkpoint/restart. It does not claim
historical World, decision, service, or save-file parity.
