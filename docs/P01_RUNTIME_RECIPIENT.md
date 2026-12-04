# Verify and install the P01 runtime without a compiler

The P01 runtime is an offline fictional simulation demonstration, not a
clinical model. The recipient installer requires Python 3.12 and no Rust,
Cargo, Git, or network access. The runtime package must match the actual
recipient platform: Linux GNU, macOS, or Windows MSVC, on x86-64 or ARM64.
A target label does not guarantee support for every OS or system-library
version. Execute the smoke check on the machine that will run it.

Before installing, obtain the expected **archive SHA-256** and full **source
revision** from a separately trusted channel. Do not copy the expected SHA-256
from the archive's adjacent checksum file if both were received from the same
untrusted source. This is digest verification against a supplied trust anchor,
not signature verification or proof of the publisher's identity.

Run from a directory you control. Choose a new output directory; an existing
file, symbolic link, or directory will not be overwritten. Use `python3` below
(`py -3.12` on Windows if applicable).

```sh
python3 scripts/install-p01-runtime.py install <archive.tar> \
  --install-dir p01-local --expect-sha256 <trusted-sha256> \
  --expect-revision <trusted-full-revision>
```

Installation authenticates the archive bytes against the expected digest
before interpreting the tar. Only the canonical four regular-file members
are accepted. The installer checks the manifest, exact source revision and
native target, member checksums and executable checksum. It does not execute
the installed program.

Run the separate acceptance check with the same trusted values:

```sh
python3 scripts/install-p01-runtime.py smoke \
  --install-dir p01-local --expect-sha256 <trusted-sha256> \
  --expect-revision <trusted-full-revision>
```

The check re-verifies the installed bytes against the originally trusted
archive digest before executing a disposable copy. It runs the actual
calculated transfer fixture and checks that both separately saved checkpoints
resume to their exact uninterrupted trace suffix without modifying the
checkpoint. This is local runtime acceptance, not medical validation or a
check of the intended source build. Producers can separately use
`scripts/package-p01-runtime.py verify` for the pinned-source rebuild check.

## Vérifier aussi les chemins récents du démonstrateur

Les outils versionnés ci-dessous s’exécutent **après** la vérification
et l’installation d’un paquet d’une révision qui les prend en charge.
Ils supposent que le binaire et les scripts proviennent d’une source
déjà vérifiée ; ils n’authentifient pas un exécutable inconnu.

```sh
python3 scripts/verify-p01-installed-authored.py --binary p01-local/simumonde-medical
python3 scripts/verify-p01-installed-feedback.py --binary p01-local/simumonde-medical
```

Sous Windows, le nom du binaire finit par `.exe`. Cette qualification
teste les deux coupures du programme fictif, les observations causales,
l’absence explicite de la mesure de saturation et les deux démonstrations
de rétroaction. Les exécutions se font avec des fichiers temporaires, pas
dans le dépôt ni dans les données de l’utilisateur. En CI, le rapport
rattache le binaire effectivement vérifié à l’empreinte de l’archive, à
la révision source et à la cible native. La validation reste limitée aux
cas synthétiques et versions de plateforme exercés ; elle ne vaut ni
publication, ni obligation de compatibilité interversions, ni usage clinique.
