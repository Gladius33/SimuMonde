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

### Estimer une position à partir de deux observations publiées

`simumonde-mobility sample-position AVANT APRES PHASE ID SECONDES` lit
deux trames locales `SMCFRM01` déjà sauvegardées. Il n’avance pas
l’horloge, ne charge pas de sauvegarde du monde et ne lance pas de serveur.
Deux révisions ordonnées, la phase attendue et l’ID dans la trame la plus
récente sont requis. Une requête avant ou après la fenêtre donne la
coordonnée à la borne ; une arrivée sans ligne ancienne est signalée
séparément. À temps identique, la réponse utilise la publication récente
sans fabriquer de mouvement. La sortie TSV est une observation dérivée,
pas une trame publiable ou un état de simulation. L’opérateur doit
choisir deux trames du même flux ; la phase n’est pas une preuve d’origine.

### Produire et lire une trame issue d'un checkpoint natif

`simumonde-admission-map clock-observation FICHIER 10 > trame.smcfrm`
lit un checkpoint d'admission déjà publié et projette au plus dix positions
par identifiant stable. Le format binaire `SMCFRM01` contient la phase
d'admission (7411), la révision et le temps du checkpoint, pas les files
ni les autres données de l'état. Les bits de mouvement et d'objectif ne
sont pas renseignés. Le checkpoint n'est ni réécrit ni avancé. Le fichier
de sortie doit être choisi par l'opérateur (ne pas rediriger vers la source).

Deux trames prises dans la même exécution et classées par révision
peuvent ensuite être lues par `sample-position` sans l'état d'origine.
Des révisions ou une phase identiques ne prouvent pas la provenance.

### Plusieurs clients sur un même checkpoint

Les changements de navigation en CLI et HTTP utilisent le verrou d'écriture
coopératif du dossier privé. Un appel lorsque le verrou est détenu ne
publie rien et peut être retenté avec la même clé. Si la publication a
changé après l'ouverture du serveur, celui-ci refuse également l'écriture :
rouvrir le checkpoint (redémarrer le serveur) avant de retenter. Une
commande déjà enregistrée rend son reçu initial après réouverture sans
écrire à nouveau. Ne pas supprimer le fichier de verrouillage en service.
Le contrat ne protège pas contre un programme qui ignore ce verrou.
