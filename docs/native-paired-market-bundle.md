# Démonstration native hors ligne Centre / Est

Ce paquet contient le binaire Rust `simumonde-paired-market`, un petit
relevé TSV d'observations de référence et ce guide. Aucun serveur ni autre
paquet SimuMonde n'est requis pour exécuter le programme installé. Le profil
compile Agents et Core, avec seulement `economy,navigation,behavior,social`
sur Agents : pas de couche clinique, de bibliothèque de jauges abstraites, de
navigateur ou de moteur graphique. Le scénario règle des comptes fictifs,
pas des transactions réelles.

## Après installation

Sur un système Linux x86_64 GNU et dans un répertoire privé, après avoir
vérifié la provenance de l'archive et installé le profil `paired` avec
l'installateur du dépôt :

```sh
bin/simumonde-paired-market demo paired.state
bin/simumonde-paired-market inspect paired.state
bin/simumonde-paired-market demo continuous.state --uninterrupted
cmp paired.state continuous.state
```

Les deux commandes `demo` demandent un nom de fichier **neuf**. Elles jouent
une fermeture du Centre, une vente à l'Est, une réouverture et un cycle de
paie et de fret. Le scénario redémarre la partie économique en cours de
route, sauf pour la variante `--uninterrupted`. L'inspection rouvre le
fichier en lecture seule. La comparaison montre la continuation native
exacte du périmètre simulé.

Quatre résidents, leurs portefeuilles et deux caisses sont fictifs. L'exemple
vérifie la file d'attente, le paiement aux débiteurs d'origine, le fret et la
conservation de 80 unités monétaires. Le TSV sert de témoin des phases
commerciales historiques observées ; le programme ne le lit pas pour
produire sa sortie. Les arrivées sont synthétiques sur les véritables
bâtiments configurés. Il ne s'agit pas d'une migration complète de World,
ni d'une qualification commerciale ou d'un module médical.

Utilisez un seul écrivain par fichier et un système de fichiers local privé
qui autorise les liens physiques. Le contrôle CRC détecte des corruptions
accidentelles ; il n'authentifie pas le fichier et ne garantit pas la
résistance à une coupure de courant.
