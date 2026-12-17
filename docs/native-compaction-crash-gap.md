# Historical compaction boundaries: reference, native projection and gap

Cases 202–204 are **partial**. The private v0.4.126 archive contains the
original SIGKILL tests. Run only these three named tests via a pinned local
archive, Node.js 24 and a Unix runner:

```sh
python3 scripts/verify-archived-crash-cases.py /path/to/SimuMonde-v0.4.126.zip
```

The original tests actually kill an isolated child at each selected cut,
recover the archive's in-memory state, then persist and reopen a second
advance. They have not been copied into this repository. A successful
historical run proves those reference assertions, not a Rust match.
CI checks the audit's receipt parser without shipping the private archive.

| Case | Historical cut | Separate migration evidence | Remaining gap |
|---|---|---|---|
| 202 | intent synced as the old base remains published | The [explicit old-base proof](legacy-v3-compatibility.md#explicit-pending-compaction-predecessor-proof) can seed a supported typed subset from a frozen verified predecessor and exact journal. | Rust does not automatically reopen and finish the legacy writer's transaction. |
| 203 | successor checkpoint synced before clearing the old journal | The [explicit successor proof](legacy-v3-compatibility.md#published-successor-with-a-retained-predecessor-copy) accepts the bounded typed subset only against the exact saved predecessor and full chain. | An arbitrary legacy data directory is not an authoritative native restart. |
| 204 | successor published and old journal cleared, intent still present | The [cleared-cut check](../scripts/legacy-cleared-clock.py) needs independent prior proof and can initialize only an empty neutral clock. | No full native World, old state or command receipts are restored. |

These observations do not verify native compaction equivalence or close
M01-04, M06-02 or M07-01. No test category is removed.

## Exact native-to-native handoff

For a neutral clock with extensions already running natively,
`ClockedExtensionCheckpoint::export_snapshot` reads one current, committed
publication including retained receipts. A stale sender is refused. The
recipient can install those exact bytes in a fresh path with
`receive_snapshot_checked` using the same trusted phase and schemas. Supply
the expected revision and application invariants from outside the incoming
snapshot. For example, require the intended revision, tick, remaining debt
and exact value in a host-owned section. Never infer the expected revision
from the bytes being received. Use an authenticated channel to bind the
selected bytes and source identity; this API does not authenticate either.

Reopening the recipient preserves the same bounded receipt window: retrying
an exact retained command returns its original result, does not run its
processors again, and leaves the snapshot unchanged. The next fresh command
can then continue like an uninterrupted native run. The API does not discover
or promote staging files, overwrite a publication, simulate power loss, or
migrate an arbitrary historical JavaScript World. A well-formed envelope by
itself is not proof that its source was ever committed.

## Archive save-lock suite and the bounded native overlap

Run cases 243–245 against the pinned archive, with Node.js 24 on Unix.
Optionally supply the locally trusted Cargo executable to run the separate
native witness from the current checkout:

```sh
python3 scripts/verify-archived-crash-cases.py /path/to/SimuMonde-v0.4.126.zip \
  --save-lock --native-cargo /path/to/cargo
```

The native CLI refuses a competing write while a child owns the lease,
then reopens the committed clock after forced termination. The
`backup-reviewed` operation binds the copy to the exact reviewed V2
publication, including the receipt window, and never overwrites an
existing destination. In the native witness, source and backup replay
the previous receipt without advancing, then continue to identical bytes
on the next command. This is native clock authority, not a reconstruction
of the old World. The original case 244 checks the byte-triggered journal
compaction. A separate local witness triggers that same condition in the
archived writer with a real v3 World: two delta records are below the
50-record limit, while their combined byte size exceeds the selected
threshold. It compares a preserved replayable journal with the finalized
archive snapshot at that same point, then independently opens exact and
equal Rust navigation and admission checkpoint bytes. The Rust writer
does not reproduce the archived compaction trigger or restore an entire
World. Case 244 stays partial. In the separate case 243 witness, a native owner commits three ticks,
then holds its writer lease in one process. A second process can read
the status but cannot write. After the owner exits normally, the same
refused command succeeds once, and its retry only replays the receipt.
The checkpoint bytes remain unchanged during contention and normal
owner exit. This is overlap on cooperative lock exclusion and release,
not equivalence of the native clock and the historical backend's
lifetime lock. Case 243 remains partial.
These checks do not qualify power-loss behavior or close a migration criterion.

### Exporter le point exact après la disparition du writer

Sur Linux, un opérateur qui possède le jeu de fichiers d'origine et ses
empreintes approuvées peut exporter le point v3 matérialisé, sans toucher
à l'original. Aucun export si le writer détient encore son verrou, si le
marqueur d'origine manque, si un intent de compaction est présent, si le
journal n'est pas le voisin exact, ou si des reçus non portés sont présents.

```sh
python3 -B scripts/export-frozen-legacy-checkpoint.py world.json \
  --journal world.json.journal --capture-pins CAPTURE_APPROUVEE.json
```

La sortie est un plan, pas un état exporté ni une preuve que le writer a
été tué. Pour l'export, relancer avec `--expect-plan-sha256` calculé sur
cette sortie exacte et `--destination` vers un fichier JSON absent dans
un autre répertoire. La prise de verrou partagée dure jusqu'à la
publication ; elle ne protège pas contre un écrivain non coopératif.
En cas de réponse incertaine, vérifier le fichier déjà présent avec
`--verify-existing COPIE.json --expect-snapshot-sha256 EMPREINTE` depuis
le plan approuvé. Ce contrôle ne relit pas l'origine et ne rejoue rien.

Le cas 245 reste partiel. L'essai isolé tue le backend d'origine, vérifie
que sa réouverture voit le tick commis 3, exporte les mêmes octets que
la persistance d'origine, puis rouvre exactement la projection navigation
native. Il ne démontre ni migration du World complet, ni récupération
des reçus historiques, ni résistance à une panne matérielle.

### Reprendre deux membres Rust sans l’ancien producteur

Conserver le **plan** d’export avant publication (pas son accusé marqué
`published: true`) et son empreinte obtenue indépendamment. Après avoir
vérifié la copie, transférer le JSON gelé et ce plan dans un répertoire
privé. Le producteur, le journal et son verrou ne sont plus nécessaires :

```sh
python3 -B scripts/review-frozen-neutral-cut.py GELE.json \
  --export-plan PLAN.json --expect-export-plan-sha256 SHA_PLAN \
  --navigation-bin NAV --navigation-sha256 SHA_NAV \
  --admission-bin ADMISSION --admission-sha256 SHA_ADMISSION --ttl-seconds 30
```

Conserver le résultat exact `REVUE.json`. Le même appel avec
`--expect-review-sha256 SHA_REVUE --publish NOUVEAU.cut` publie sans écraser.
Il lie les octets au plan approuvé puis les moteurs relisent leur
projection. Le conteneur natif garde l’origine « octets nus vérifiés » ;
l’empreinte du plan de l’export figure dans la revue et l’accusé externes,
pas comme une preuve fabriquée de rejeu à la réception.

Si l’accusé de publication manque, contrôler le fichier existant avec
`review-frozen-neutral-cut.py --verify-existing NOUVEAU.cut --bundle-sha256 SHA_CONTENEUR --approved-review REVUE.json --expect-review-sha256 SHA_REVUE`.
Cette vérification compare les empreintes et le contenu du conteneur sans
écrire, retrouver le JSON gelé ou démarrer un moteur. Elle ne remplace pas
la lecture typée : transmettre séparément `native_review_sha256` et les
empreintes de réception à `receive-neutral-world-cut.py` pour navigation et
admission. Il n’y a ni autorité de conservation des commandes historiques,
ni restauration de tout le World, ni nouveau critère qualifié (M01-04 et
M06-02 restent ouverts).

Pour rapprocher aussi les empreintes conservées séparément après l'arrêt
du producteur, ajouter ensemble `--export-plan PLAN.json` et
`--expect-capture-pins CAPTURE_APPROUVEE.json` à la commande
`--verify-existing`. Le plan doit correspondre à l'empreinte déjà fixée
dans la revue et les empreintes indépendantes doivent correspondre au
plan. Seul ce contrôle ajoute `capture_pins_matched: true` au reçu.
Le fichier source, son journal et les binaires natifs ne sont pas requis.
Ce rapprochement ne rejoue ni le journal ni le scénario.
