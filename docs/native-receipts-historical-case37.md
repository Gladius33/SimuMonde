# Cas historique 37 : conservation et restauration des reçus

Le cas 37 de v0.4.126 est isolé du World et de son serveur HTTP. Le test
original ajoute 1 025 réussites au magasin borné, vérifie que le premier
reçu a été évincé, recharge les reçus restants dans l’ordre et refuse une
entrée persistée en double.

Depuis le dépôt de confiance, avec Node.js 24 et le compilateur Rust
épinglé, reproduire la confrontation avec l’archive de référence privée :

```sh
python3 scripts/verify-archived-receipts-case37.py \
  --archive /chemin/de/confiance/SimuMonde-v0.4.126.zip
```

Le contrôle exige le SHA-256 de l’archive puis du seul module JavaScript
de reçus avant exécution. Le test Rust appelle directement les API natives
de conservation et de restauration ; il n’exécute aucun scénario métier,
n’ouvre pas de serveur et ne relit pas de sauvegarde d’utilisateur. Les
deux projections comparent exactement les 1 024 couples clé/résultat
retenus (du résultat 1 au résultat 1 024), l’éviction FIFO, le round-trip
et le rejet du doublon. Le test Rust vérifie aussi qu’un doublon persistant
ne remplace pas l’état déjà validé. La preuve locale de cette projection
est `50ad5c73703e4f928ac9ef1f6926c5940120edc3e007a2bbdd2d9110dae7ecff`.

La correspondance est comportementale et bornée à ce cas. Le format
binaire natif n’est pas le JSON historique ; les clés sont les mêmes
mais les digests natifs de cet essai sont fournis, ils ne prouvent pas
un hachage canonique JSON commun. Ni les accusés HTTP, ni la persistance
des commandes métier, ni le cas 36, ni la V1 ne sont qualifiés par ce test.
L’archive et son source ne sont jamais ajoutés au dépôt. La CI publique
exerce la projection du magasin Rust sans utiliser l’archive privée.
