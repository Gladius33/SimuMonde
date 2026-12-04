# M06-04 : preuve du chemin de récupération et du contrat de rendu

Cette matrice relie les preuves du moteur neutre et de la reprise historique
navigation. Les chemins testés et les limites sont nommés. La matrice ne
change pas le registre tant que le lot qui apporte la preuve intégrée
n’a pas passé la CI des trois cibles et été fusionné.

| Partie du critère | Cas concret et résultat exigé |
| --- | --- |
| Provenance de la migration | Du JSON v3 réel : route, fermeture et file persistent après publication native ; source nue et paire vérifiée convergent vers les mêmes octets. [Test](../scripts/tests/test_migrate_pinned_legacy_navigation.py) `test_archived_v3_route_closure_and_wait_survive_one_native_cut`. |
| Autorité malgré interruption de la migration historique | Le vrai écrivain ancien est arrêté après synchronisation de l’intention, puis dans un autre scénario après publication du successeur. La migration n’accepte que la preuve suffisante épinglée, produit la même navigation que la copie de contrôle, et refuse le journal déjà vidé. [Test](../scripts/tests/test_migrate_pinned_legacy_navigation.py) `test_actual_compaction_preserves_typed_navigation_plan_and_refuses_missing_chain`. |
| État invalide et refus avant écriture | La projection textuelle valide mais dont un résident est en file alors qu’il est déjà dedans est refusée par le vrai moteur ; une preuve périmée ou la mauvaise géométrie ne peut pas publier. Un candidat V2 complet mais non publié n’est jamais promu, et un candidat tronqué se distingue d’un état incompatible. [Tests](../scripts/tests/test_migrate_pinned_legacy_navigation.py) `test_typed_preflight_accepts_only_the_cut_the_native_engine_can_open`, `test_reviewed_plan_precondition_binds_projection_before_publication`, `test_typed_recovery_does_not_promote_a_complete_navigation_stage`. |
| Arrêt avant publication du moteur natif | Le vrai écrivain de l’horloge est tué, d’une part après l’en-tête, d’autre part après synchronisation. Seul l’ancien fichier engagé conserve son autorité et permet de redémarrer. [Tests du socle](../crates/simumonde-core/src/command_checkpoint.rs) `killed_writer_leaves_only_the_previous_target_authoritative` et `killed_writer_cannot_publish_a_synced_next_clock`. |
| Arrêt après publication et avant la réponse complète | Le vrai moteur navigation est tué pendant sa réponse. Depuis un autre processus, le reçu est retrouvé sans répéter la commande. Le checkpoint et sa trame récupérée sont identiques à un témoin non interrompu ; la trame du tick précédent est refusée, et la prochaine avance rejoint les mêmes octets. [Test intégré](../scripts/tests/test_migrate_pinned_legacy_navigation.py) `test_receipt_list_reconciles_real_writer_killed_before_complete_reply`. |
| Contrat de rendu livré | Diagnostic sans interface ni navigateur : trames existantes SMRFRM01, encodage et lecteur indépendant, sélection explicite, aucun résultat partiel pour une trace invalide, refus des octets en trop et des états non publiés. [Spécification des octets](../crates/simumonde-core/src/render_frame.rs), [procédure](native-historical-navigation-kit.md), [preuve du paquet extrait](../scripts/verify-native-historical-navigation-kit.py). |

Les scénarios de processus historique et d’admission/navigation diffèrent
des vérifications natives de l’horloge sur les trois systèmes. Le kit
historique de cette matrice est testé sous Linux x86-64, et les vérifications
Rust générales sont séparées par cible. Les fichiers d’étape ne prouvent
jamais la lignée. Aucune promesse de durabilité après panne électrique,
d’écriture concurrente, d’authenticité cryptographique ou de reprise World
générale. Les tests de parité complète du monde et du navigateur restent
des critères distincts (M06-02, M07-01, M07-02). Les données historiques de
preuve restent hors des paquets et du dépôt.
