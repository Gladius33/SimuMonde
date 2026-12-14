# P01 : dossier de décision de remise technique

**Périmètre :** démonstrateur logiciel fictif, ni produit clinique ni V1
SimuMonde. P01 ne prédit pas l'état d'un patient et n'offre ni saturation
calculée, ni diagnostic ni traitement. La reproductibilité logicielle
n'est pas une validation médicale.

## Ce qui peut être vérifié avant une décision

1. **Révision et cible.** Relever le commit exécuté par la CI, le commit
   fusionné et l'arbre qu'ils ont en commun. Un paquet ou un reçu
   reste associé à sa révision de construction. Limiter la confiance aux cibles
   effectivement exercées. Voir le [registre des preuves](P01_PREUVES_RECENTES.md).
2. **Paquet réellement conservé.** Comparer deux constructions, vérifier
   l'empreinte obtenue de manière indépendante, installer dans un dossier
   neuf sans chaîne de compilation et rejouer le scénario annoncé.
   Une preuve d'exécution CI n'est pas le paquet qui a été exécuté.
   Les runners ne conservent pas actuellement les ZIP comme artefacts.
   Voir la [procédure de réception](P01_RUNTIME_RECIPIENT.md).
3. **Vérifications fonctionnelles et bornes.** Pour un scénario fictif :
   reprise exacte, refus des entrées hors contrat sans ligne partielle,
   non-écrasement du point de reprise et refus d'une source différente.
   Ces preuves sont bornées aux cas choisis, sans garantie de durabilité
   face à une coupure d'alimentation ni prise en charge d'un dossier
   d'écriture partagé ou modifié en concurrence. Le code natif d'extension
   est explicitement sélectionné par l'hôte ; ce n'est pas un bac à sable.
4. **Droits et décision.** Préciser le destinataire, distinguer remise
   privée et publication, obtenir l'accord sur le périmètre et les droits
   de remise, puis vérifier les octets reçus. Une empreinte n'est pas
   une signature ou une licence. Ce dossier n'accorde aucun droit ni ne
   choisit de licence.

La preuve de remise doit identifier la révision, la cible, le paquet
effectivement reçu et l'essai exécuté. Tant que la décision et la remise
autorisée n'ont pas eu lieu, **P01-12 reste ouvert**. Les critères
historiques du socle et le total V1 restent séparés.

### Inventaire logiciel du kit autonome

Vérifier le ZIP à partir d'une source de confiance séparée, puis générer
un relevé CycloneDX 1.6 sans exécuter le contenu du kit :

```sh
python3 -B scripts/p01-standalone-sbom.py KIT.zip \
  --kit-sha256 SHA_ZIP --expect-revision COMMIT --expect-target CIBLE > runtime.cdx.json
```

Répéter la commande avec `--verify-bom runtime.cdx.json` pour faire
comparer l'inventaire existant aux octets du ZIP et du TAR intérieur.
La cible est explicite et peut différer de celle de l'ordinateur qui fait
le contrôle ; cela ne vérifie pas l'exécution sur cette cible. Le relevé
comprend les huit entrées des deux archives, avec taille et empreinte de
chaque fichier. La [composition CycloneDX](https://cyclonedx.org/docs/1.6/json/)
est déclarée incomplète : ni les bibliothèques système, ni l'ensemble de
la chaîne de compilation, ni les fournisseurs médicaux optionnels ne
sont inventoriés. Pas d'affirmation de licence, d'approbation de remise,
de signature ou de qualification clinique.

### Vérifier le format et l'architecture avant installation

Le format natif et la machine déclarée se vérifient sur l'exécutable
contenu dans le TAR intérieur, après comparaison des deux archives :

```sh
python3 -B scripts/verify-p01-native-kit.py KIT.zip \
  --kit-sha256 SHA_ZIP --expect-revision COMMIT --expect-target CIBLE
```

La commande ne crée aucun fichier et n'exécute ni le binaire ni
l'installateur du ZIP. Elle contrôle un en-tête ELF64, Mach-O64 mince
ou PE32+ selon la cible et refuse une architecture différente, même
si les manifestes et empreintes ont été recalculés. Avec une matrice
épinglée, `verify-p01-candidate-artifacts.py --verify-native-headers`
fait le même contrôle pour chaque kit fourni.

Le rapport ne prouve ni la compatibilité des bibliothèques sur la machine
du destinataire, ni l'installation ou l'exécution sur cette machine.
Il ne donne aucun droit de publication et ne valide aucun usage médical.

### Reçu local réunissant paquet, installateur et inventaire

Pour un seul kit réellement conservé, obtenir hors du ZIP les empreintes
attendues du kit **et de son installateur**, ainsi que la révision, la
cible et l'inventaire CycloneDX à contrôler. Faire ensuite un contrôle
commun, sans exécuter de contenu livré :

```sh
python3 -B scripts/review-p01-recipient-kit.py KIT.zip \
  --kit-sha256 SHA_ZIP --installer-sha256 SHA_INSTALLATEUR \
  --bom runtime.cdx.json --expect-revision COMMIT --expect-target CIBLE
```

Le reçu associe les empreintes des archives, de l'exécutable, de
l'installateur et du BOM à la même lecture vérifiée. Un autre installateur
reste refusé même si son ZIP et son BOM ont été recalculés. Ce contrôle ne
vaut que pour les octets et l'en-tête natif du kit fourni : ni test sur
l'hôte, ni conformité clinique, ni décision de remise ou de publication.
