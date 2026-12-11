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

For a recipient without the repository, build with
`--recipient-installer setup.py` and deliver exactly the tar and that
separate installer. Obtain the two exact displayed digests independently
of the delivery. Compare both before running the installer, then run
`python3 -I setup.py KIT.tar --sha256 TRUSTED_KIT_SHA256 --target x86_64-unknown-linux-gnu`
for inspection (add `--destination NEW_DIRECTORY` to install). The
installer has no project imports and does not execute the kit. This
procedure does not authenticate a sender if both the package and its
supposed pins arrive through the same untrusted channel.

### Recevoir les trois composants après un seul rejeu

Dans la commande du receveur, remplacer la sélection individuelle par
`--component all` pour inspecter les trois empreintes et l’empreinte du
fichier tar déterministe. Après revue, reprendre les mêmes paramètres et
ajouter les trois opérateurs épinglés, une destination tar absente et
`--expect-inspection-sha256` calculé sur la sortie exacte de l’inspection.
L’archive est publiée sans écraser un fichier existant, seulement si le
rejeu depuis la genèse reproduit le successeur exact.

`RECEIPT.json` fixe la lignée, les trois noms, tailles et empreintes des
fichiers. Les trois fichiers restent des points de reprise indépendants
et peuvent être ouverts par leurs opérateurs respectifs. Le tar n’est
pas un état de monde intégré et ne synchronise pas une horloge en direct.
