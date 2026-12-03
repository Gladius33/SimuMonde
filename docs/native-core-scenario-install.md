# Install the standalone native scenario bundle

This Python 3.12+ command installs only the standalone `core-scenario` bundle.
It does not build Rust, change PATH, need admin access or contact a service.
Use a trusted copy of the repository's installer and an externally obtained SHA-256
for the exact archive. The adjacent `.tar.sha256` is checked too, but is not
independent evidence and neither checksum authenticates the publisher.

Example for Linux x86-64 GNU (the named parent must already exist and be under
your control):

```text
python3 scripts/install-native-core-scenario.py --archive simumonde-native-core-scenario-x86_64-unknown-linux-gnu.tar --target x86_64-unknown-linux-gnu --sha256 <trusted-sha256> --prefix ./scenario-local --smoke
```

On Windows use `py -3` if that's your Python launcher, the native
`x86_64-pc-windows-msvc` or `aarch64-pc-windows-msvc` bundle, and the reported
`bin/simumonde-scenario.exe`. On macOS use the native
`aarch64-apple-darwin` or `x86_64-apple-darwin` bundle. Windows/MSVC and macOS
use the host's exclusive directory move; Linux uses `renameat2(RENAME_NOREPLACE)`.
Execution also needs any native system runtime required by the artifact.
Unsupported local filesystems and missing native primitives fail closed; the
installer never falls back to a replacing move. Choose ordinary trusted local
input/prefix directories; concurrent changes to ancestor paths, other privileged
users and managed application locations are outside this contract.

Installation verifies the pinned bounded snapshot and exact canonical USTAR
inventory, checks every member hash plus native executable header, then commits
a complete fresh prefix. It refuses already occupied directories, links and
other targets at the destination, including when another installer claims it
during staging. It neither replaces, repairs nor deletes an installed prefix.
The only temporary files are created inside a fresh stage; no power-loss or
signature guarantee is implied.

By default no archive code is run. With `--smoke` the pinned executable first
initializes and advances a disposable checkpoint outside the prepared image,
then reopens and retries the receipt without changing checkpoint bytes.
Smoke failure prevents prefix publication. After install, use the JSON
`binary` path relative to the prefix and keep scenario checkpoints in a separate
ordinary writable directory. Example:

```text
scenario-local/bin/simumonde-scenario init trial.checkpoint 50 1 scenario-local/plans/smoke.plan
scenario-local/bin/simumonde-scenario advance trial.checkpoint my-first-interval 200
scenario-local/bin/simumonde-scenario verify trial.checkpoint
```

Native acceptance (uses the pinned toolchain and builds only the offline core):
`python3 -m unittest discover -s scripts/tests -p test_install_native_core_scenario.py -v`.
It installs, explicitly runs the installed executable in real processes, tests
retained checkpoint state, and exercises wrong-target, corruption, rehashed
noncanonical input and no-replace rejection. Linux x86-64 GNU was exercised
locally; run the same suite on native Windows and macOS to qualify those
installer implementations. A portable implementation is not native test evidence.

## Inspect an installed prefix without changing it

Use `audit-native-core-scenario.py verify-prefix` or
`audit-native-core-scenario.py plan-removal` with the same `--archive`,
`--sha256`, `--target` and `--prefix` flags as the installer. Both recheck the
canonical pinned reference. Only exact ordinary installed files with the
original bytes and permissions and no other hard links are listed as possible
removal candidates. The plan does not delete anything, does not list directory
removals and does not print shell commands. Any absent file is listed as
missing; a file behind a substituted/symlinked expected directory is blocked,
never opened. Modified and foreign entries are preserved. Foreign directories
are not recursed even if readable. Treat results as a point-in-time inspection,
not permission to delete later after the prefix might have changed.

Exit **0** means an intact exact inventory; **2** means divergence with JSON
listing safe candidates (plan mode), preserved paths, missing entries and
blocked entries; **1** means the audit was refused or could not complete, with
no partial plan. A physical prefix path through ordinary directories is
required; the path itself and ancestors cannot be symlinks. The walk is
bounded to 64 actual entries and refuses changes detected during inspection.
This audit is qualified on Linux and requires POSIX descriptor-relative,
no-follow access; it refuses unsupported hosts, including Windows. It never
starts an executable or changes PATH. The install command is separate.
