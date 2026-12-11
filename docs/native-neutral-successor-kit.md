# Neutral successor recipient kit

The kit contains the three independent Linux executables and the bounded
recipient scripts. It contains no archive, save, model or reference data.
Build with `scripts/package-native-neutral-successor.py` and independently
trusted SHA-256 values for the three exact executables used to create the
reviewed overlay. Keep the emitted kit digest separately from the tar.

A returned component is independently usable, not a fully restored World,
and the kit does not create a common live clock.

Verify the pinned tar with `scripts/install-native-neutral-successor.py
KIT.tar --sha256 TRUSTED_SHA256 --target x86_64-unknown-linux-gnu`.
Inspection writes nothing. Add `--destination NEW_DIRECTORY` to install
the checked files in a private, fresh directory. Do not share that working
directory with other writers. The verifier never executes an installed file.

Run the installed `scripts/receive-neutral-rng-successor.py` with the
original review and successor pins. When extracting one member, supply the
three installed binaries from `bin/` and the pin of the inspection output.
No repository, build tools or Node are required on the recipient PATH for
that frozen overlay/successor workflow. The binaries must match the reviewed
operator pins and be runnable on the receiving Linux system.
