## Vérifier un successeur déjà publié sans le rejouer

Le kit Linux v6 est un sur-ensemble du v5. Il contient en plus le lecteur
en lecture seule du successeur à deux composantes, sans sauvegarde
historique ni dépendance à Node, à Git ou au navigateur. Les anciens
formats de kit ne changent pas.

Après installation du kit depuis son empreinte approuvée, reprendre
l’empreinte du successeur, celle de la revue d’origine et celles des
exécutables **depuis les reçus de confiance**, pas depuis les fichiers
que l’on cherche à vérifier :

```sh
python3 -I scripts/receive-neutral-successor-member.py FINAL \
  --successor-sha256 SHA_FINAL --original-review-sha256 SHA_REVUE --verify-both \
  --navigation-bin bin/simumonde-historical-navigation --navigation-sha256 SHA_NAV \
  --admission-bin bin/simumonde-admission-map --admission-sha256 SHA_ADMISSION
```

Le résultat atteste que les deux lecteurs ont retrouvé leurs reçus natifs
et leurs états attendus dans le même fichier déjà publié, sans modifier
le fichier ni avancer un moteur. Une seule composante invalide suffit
pour refuser sans reçu partiel. Ce résultat n’atteste ni la chaîne
intégrale des parents, ni la persistance après une coupure physique,
ni la migration du World complet. Les deux moteurs restent indépendants.
