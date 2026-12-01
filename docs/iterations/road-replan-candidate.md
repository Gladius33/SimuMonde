# Next candidate — selective road replanning

Eight actual reference World.setRoadClosed observations from the verified V0.4.126 archive. Stage affected routes atomically before committing road topology. Retry only unreachable routes upon reopening; preserve unaffected journeys on closure; preserve admission requests and goals. Two Rust tests written, CI pending. No new dependency or public license. Causal event integration remains pending full world orchestration. Reconcile with mobility metrics candidate and update shared iteration records before merge.
