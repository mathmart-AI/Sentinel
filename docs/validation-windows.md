# Validation de Sentinel sur Windows

Cette procédure sépare les essais de lecture des opérations qui modifient un vrai PC. Une compilation croisée ne valide ni une session Windows ni le catalogue de pilotes de votre machine.

## Vérification rapide sans modifier les réglages

1. Sur un PC Windows 10 ou 11 x64 de test, vérifiez l’empreinte de l’installateur comme indiqué dans le [guide](../README.md). Ne désactivez pas SmartScreen ni l’antivirus. Notez la version de Windows, la langue et le type de compte.
2. Installez Sentinel. Seul le programme d’installation doit demander des droits élevés à ce stade. Vérifiez le raccourci Bureau, le menu Démarrer, l’entrée dans Applications et les trois fichiers `Sentinel.exe`, `Licences.txt` et `Desinstaller.exe` dans le dossier `Sentinel Maintenance` de Program Files.
3. Ouvrez Sentinel normalement depuis un compte administrateur avec UAC actif. Refusez la demande à l’ouverture : le mode standard doit conserver les lectures sans répéter la demande. Cliquez sur **Activer les droits**, acceptez, vérifiez l’indicateur de session. Ni console, ni serveur HTTP, ni navigateur. Un second lancement signale la fenêtre existante. À la fermeture, l’assistant doit se terminer, sans service ni tâche planifiée. Essayez aussi hors ligne : la recherche de version en arrière-plan ne doit ni bloquer le démarrage ni afficher une fausse alerte de mise à jour.
4. Cliquez sur **Lancer le bilan**. Comparez au moins la carte graphique, sa version, le stockage et la mémoire avec le Gestionnaire de périphériques et le Gestionnaire des tâches. Une valeur indisponible ne doit pas être présentée comme une réussite.
5. Ouvrez **Matériel**, filtrez par fabricant ou par version et testez **À vérifier**. Ouvrez **Profils**, changez d’onglet sans appliquer. Vérifiez qu’un portable ne se voit pas proposer le passage en haute performance par le profil Jeu.
6. Dans **Sécurité**, vérifiez les dates et le mode de Defender. Lancez l’audit avancé puis le diagnostic complet dans la session autorisée. Aucune nouvelle demande UAC de Sentinel ne doit apparaître. Les politiques d’entreprise ou un autre antivirus peuvent limiter les résultats.
7. Si une nouvelle version est proposée, cliquez sur **Plus tard** : aucun téléchargement, aucune fermeture. Ouvrez **Mises à jour** et vérifiez que l’offre reste accessible sans nouvel encart pendant cette session. La recherche doit se faire sans installation ni acceptation de licence. Naviguez pendant la recherche et revenez au résultat. Comparez les sources, les versions et les exclusions aux propositions de Windows Update, de WinGet et de [l’index complémentaire](pilotes.md). Cochez une famille de pilotes, sélectionnez toutes les applications d’un filtre et décochez-en une. Vérifiez le récapitulatif **Installer la sélection** puis annulez. Ouvrez **Tout mettre à jour** et annulez : les cases précédentes doivent rester inchangées. Comparez **Inventaire Windows** et **Offres WinGet**. Vérifiez la persistance des options dans **Profils** et l’exclusion des offres facultatives désactivées dans le lot automatique.
8. Dans **Entretien**, lancez uniquement l’estimation. Testez les catégories et annulez la confirmation. Vérifiez l’historique et l’ouverture du dossier de rapports.
9. Dans **Diagnostics**, lancez le **Diagnostic complet**. Décochez **À examiner**, cherchez une clé puis un numéro d’événement. Comparez au moins un groupe avec le journal correspondant (source, numéro, heure et fréquence). Une détection passée ne doit pas être présentée comme une infection active. Vérifiez les [limites de lecture](diagnostics.md). Un compte standard et un autre compte administrateur pour l’UAC permettent de contrôler que les préférences affichées sont bien celles de l’utilisateur initial.
10. Dans **Entretien**, analysez le magasin de composants sans demander son nettoyage. Comparez la recommandation et le nombre de paquets à DISM. Vérifiez séparément le diagnostic de fragmentation et l’unité affichée selon le fournisseur. Pas de défragmentation, de TRIM ou de réparation pendant ces lectures.

11. Dans **Démarrage**, comparez plusieurs applications avec le Gestionnaire des tâches, les tâches de connexion avec le Planificateur et les services automatiques avec Services. Contrôlez les mesures uniquement si disponibles (événement 101 des sept derniers jours, RAM actuelle par chemin). Filtrez, annulez une confirmation. Aucune commande ne doit être proposée sur une tâche, un service, un composant système ou une protection.
12. Pendant une lecture, changez de page, réduisez puis restaurez la fenêtre. Une seconde opération doit être refusée. **Voir le suivi** doit rejoindre la page de départ. Laissez se terminer l’analyse sur une autre page : la consultation ne doit pas être interrompue, le bon rapport doit être conservé.

13. Sous **Mises à jour**, vérifiez l’horodatage UTC du catalogue signé. Sans lancer d’installation, conservez une sélection et passez une échéance de six heures (ou mettez la VM en veille plus de six heures). La sélection doit rester intacte. Utilisez **Actualiser** pour recalculer la liste. Sur une VM sans connexion, distinguez le cache non expiré, l’index de secours et les sources Windows indisponibles.

## 6.6.0-preview.1 · [Séries, retour et export local](series.md)

Vérifier le [parcours de la préversion](series.md#sur-un-pc-de-test). Les tests `cargo test --locked -- benchmark::` utilisent des valeurs fictives. Ils ne lancent ni évaluation, ni réglage de profil sur le poste de développement. Ajouter la stable 6.5.0 aux mises à niveau de la prochaine livraison après sa publication.

## 6.5.0 · [Benchmark](benchmark.md)

Tester d’abord les données synthétiques : `cargo test --locked -- benchmark::`. Les tests ne lancent pas d’évaluation. Vérifier aussi `cargo test --locked --features store` : la commande de benchmark est inconnue dans cette édition.

La validation manuelle sur VM jetable exécute `cargo test --locked windows::benchmark::tests::live_read_only -- --exact --ignored --nocapture`. Elle lit le contexte du PC et demande le dernier bilan, sans enregistrer d’essai ni lancer WinSAT. L’absence de composant ou de bilan est admise et signalée. Les journaux n’affichent pas les scores, les identifiants ou les noms des composants. Le test de mise à niveau inclut la stable précédente 6.4.0 avec relance, réduction et restauration de la fenêtre par l’icône de notification.

Le [parcours sur PC dédié](benchmark.md#recette-sur-pc-dédié) est distinct des tests automatisés. Il requiert un accord pour le test de charge, les éventuels changements de profil et leur restauration. Un succès sur Windows Server ne certifie ni la disponibilité de WinSAT ni la qualité des scores sur Windows 10/11.

## 6.4.0 · [Veille et alertes](veille.md)

- Sur VM jetable, les tests natifs exercent les volumes fixes sans lire de fichiers, la fenêtre de notification, la recréation de l’icône, le clic et le clavier simulés sur cette seule fenêtre et la fin du fil de messages. Vérifier la réponse réelle du shell dans le journal ; un Bureau sans Explorer ne prouve pas l’affichage visuel de l’icône.
- Après la mise à niveau 6.3.0 → 6.4.0, la VM lance aussi le binaire installé avec des options de test temporaires du compte, réduit la fenêtre, simule la sélection de l’icône, contrôle le retour de la même fenêtre puis la fermeture et retire la préférence d’essai.
- Sur PC Windows 10 et 11, tester **Profils → Veille et alertes** à 880 × 580 et en taille normale, dans les deux thèmes, puis une relance. Vérifier que la première ouverture n’active ni l’icône ni l’alerte disque. Confirmer le clic, le clavier et le clic droit dans la zone de notification, y compris si une confirmation est à l’écran. Revenir au travail en cours sans lancer une seconde opération.
- Choisir un seuil adapté à un volume de test, vérifier **Mesurer**, **Masquer** et les alertes sur **Vue d’ensemble** et **Stockage**. Ne pas remplir le disque système. Les tests synthétiques couvrent les deux côtés du seuil, la marge de 2 points, un relevé absent, la désactivation pendant lecture et le refus d’une réponse ancienne.
- Vérifier sur la durée le mode hors connexion, la reprise et « Plus tard » pendant 24 h, y compris après relance. Contrôler que la recherche manuelle reste utilisable, que le choix ne s’étend pas à une version différente et que l’encart n’installe rien par lui-même. Ne pas publier de fausse stable pour ce test.

## 6.1 · Moniteur matériel

Tests du [moniteur](moniteur.md) en lecture seule. La CI vérifie aussi le format, Clippy, les deux éditions, l’installation du futur MSIX sur VM sans soumission et le Setup de bureau depuis la 6.0.1, la 6.1.0, la 6.2.0 et la 6.3.0. Ces essais Windows Server ne remplacent pas un PC client.

```powershell
cargo test --locked monitor::tests
cargo test --locked --features store monitor::tests
cargo test --locked windows::monitor::tests::live_monitor -- --exact --ignored --nocapture
cargo test --release --locked windows::monitor::tests::live_overhead -- --exact --ignored --nocapture --test-threads=1
```

Le test natif court attend une interface active, des compteurs de disque et un seul groupe de processeurs, comme sur les VM GitHub. Il utilise aussi les deux collecteurs réels derrière les commandes de l’interface : pause avec requêtes en vol, effacement, rejet des réponses tardives et reprise. Le changement d’état de la fenêtre est simulé dans ce test. Il ne remplace pas un essai à la souris.

Le second test mesure le collecteur seul pendant 65 secondes, avec deux passages des capteurs de stockage. Pour une heure sur un poste de test, définir `$env:SENTINEL_MONITOR_HOUR = '1'` dans une nouvelle console avant la dernière commande puis fermer cette console. Les chiffres portent sur le processus de test (un cœur = 100 %, mémoire résidente, handles), pas sur la fenêtre ni sur le service WMI.

Avant stabilisation, consigner sans nom de machine ni numéro de série :

1. Windows 10 et 11 x64, français et anglais, compte standard, PC fixe et portable. Ouvrir **Moniteur** sans HWiNFO : aucun UAC additionnel. Contrôler une carte intégrée et une dédiée, comparer le nom des cartes, l’activité du moteur le plus chargé et les mémoires dédiée/partagée au Gestionnaire des tâches. Observer une même fenêtre de 60 s au repos puis en charge. La définition du CPU peut différer de celle corrigée de la fréquence.
2. Vérifier les heures au survol, les pics à 1/5/15 minutes, Pause, Reprendre et Effacer. Passer par la vue d’ensemble en cours d’analyse, masquer, réduire puis restaurer. Sur un deuxième écran, changer d’application sans réduire Sentinel : la collecte doit rester active. Contrôler le retour de veille : pas de trait ou de pic fictif pendant le trou.
3. Contrôler les débits de lecture/écriture et réception/envoi séparément. Changer d’interface, retirer proprement un disque USB de test, comparer un contrôleur avec sondes à un sans sondes. Ne jamais présenter une donnée manquante comme une valeur nulle. Vérifier le secteur, la batterie et une machine sans batterie.
4. Mesurer aussi l’application réelle pendant une heure : CPU, mémoire et handles au repos puis sous charge, vue active, hors page, en pause et fenêtre réduite. Comparer à l’accueil dans les mêmes conditions. Contrôler qu’aucun rapport ni ZIP d’assistance ne contient les courbes. Ne pas déduire un seuil de performance universel d’une seule VM.

Comparer deux essais dans chaque édition : lancer A sur une minute, réduire la fenêtre pendant 30 s, revenir sur une autre page puis au moniteur. Vérifier la fin automatique, changer l’échelle et lancer B : il dure toujours une minute. Interrompre **Refaire B** ; vérifier les deux résultats conservés. Une carte retirée, un relevé manquant ou une reprise après veille ne doivent jamais produire un écart artificiel. Effacer les essais et vérifier que les courbes demeurent.

### Estimation des caches 6.1

Sur un profil de test, comparer **Entretien** (bureau) et **Caches** (MSIX installé) sur les mêmes fichiers témoins. Vérifier les trois seuils 7/30/90 jours, le tri par allocation, les dossiers non accessibles et l’absence de chemins dans les journaux. Aucun scan à la navigation. Vérifier que le MSIX mesure le profil du compte et non ses propres données privées ; aucun bouton de suppression ni demande UAC. Sur le bureau, changer le seuil après sélection, vérifier que les cases sont décochées, puis vérifier le récapitulatif et annuler.

### Bibliothèques de jeux 6.1

Sur le PC de test, sélectionner une bibliothèque locale, cliquer sur **Analyser**, puis ouvrir **Jeux**. Comparer les tailles aux propriétés des dossiers et au lanceur. Tester une racine Steam, un jeu inconnu et deux dossiers portant un même nom sur des disques différents. Vérifier la recherche, les dossiers partagés et les cinq éléments les plus volumineux. Actualiser les volumes et contrôler l’estimation de place sur une autre lettre, y compris si elle est insuffisante. Si l’inventaire est incomplet, l’estimation doit être masquée. Aucun déplacement, lancement ou nettoyage depuis cet onglet.

## 6.2 · Jeux sur le bureau

### Fluidité et temps d’image

Sur deux [captures PresentMon](temps-image.md) terminées et comparables, vérifier le flux et la mesure retenus, la durée, le 1 % low, le P95 et le P99. Annuler la sélection, essayer un CSV incomplet et comparer deux mesures incompatibles. Contrôler que Sentinel n’installe ni ne lance de collecteur. L’import ne modifie pas les fichiers.

### Parties · copies et récupération séparée

Suivre la [recette sur fichiers fictifs](parties.md#essai-sur-fichiers-fictifs) avec un compte standard. Vérifier les deux thèmes, la comparaison et la restauration dans un répertoire neuf. Aucun essai sur une vraie partie synchronisée. Le diagnostic Store ne doit proposer ni sauvegarde ni restauration.

## Depuis la 6.0.1 · apparence et diagnostic MSIX

- Dans chaque édition, ouvrir **Thème** en bas à gauche. Tester **Sombre** puis **Clair** et vérifier la persistance après relance. Revenir à **Système**, changer le mode des applications dans Windows sur le PC de recette et revenir à la fenêtre. Les réglages Windows ne sont jamais écrits par ce sélecteur. Les deux éditions ne partagent pas leur option.
- Vérifier le menu à 880 × 580 et 1150 × 775, les statuts du bilan, l’inventaire et la carte du disque dans les deux thèmes. Changer de thème pendant une lecture puis confirmer que la tâche et la sélection n’ont pas changé.
- Pour le [diagnostic MSIX](microsoft-store.md), vérifier l’absence de demande UAC, d’installateur, de maintenance et de contrôle de version GitHub. Vérifier la fermeture et la perte des résultats de la session. Le contrôle automatisé sur Windows Server ne remplace pas un essai du paquet sur Windows 10 et 11.

## Depuis la 6.0 · applications

- **Applications → Actualiser** : comparer plusieurs logiciels présents dans les deux vues, une application du Store et une application du compte. Vérifier les filtres, les fiches non modifiables et la distinction entre tailles déclarées et mesurées. Ajouter puis retirer de la liste un portable de test. Vérifier que le fichier est intact et n’a pas été exécuté.
- **Sur une VM jetable uniquement**, tester un MSI factice, son verrouillage, l’annulation de l’aperçu et le nouveau contrôle du produit. Les workflows compilent la fixture WiX du dépôt ; `live_fixture` ne s’exécute que sur le runner GitHub prévu. Aucun essai de désinstallation sur le PC de développement.
- Vérifier le passage depuis les versions stables 5.7, 5.8 et 5.9 directement vers 6.0 avec le Setup, la relance d’une seule fenêtre et la réduction/restauration. La disponibilité du canal se vérifie après publication ; le test d’installation exerce le mode intégré de l’installateur avec les binaires réels. [Guide Applications](applications.md).

## Depuis la 5.9 · nettoyage ciblé

- Testez `cargo test --locked cleanup_` : profils jetables, six catégories, âge, conservation des sessions, cache actif ou état inconnu, fichiers liés, verrouillés, en lecture seule ou remplacés. Vérifiez le second inventaire. Les tests ne visent jamais les vrais profils.
- Dans une VM sur un compte jetable, vérifiez l’estimation puis l’annulation sans effet. Ne sélectionnez qu’une catégorie : vérifiez la variation d’espace libre et la conservation des éléments non cochés. Répétez avec un navigateur ouvert. [Périmètre et limites](nettoyage.md).

## Depuis la 5.8 · stockage et ZIP local

Utilisez un dossier de test non synchronisé et des fichiers sans valeur. L’analyse ne doit pas nécessiter l’assistant administrateur. Voir le [guide des commandes et limites](stockage.md).

1. **Mesure** : sur Windows 10 et 11, comparez les capacités des volumes et les tailles logique/allouée d’un dossier témoin avec les propriétés de l’Explorateur. Comparez un SSD et un HDD. Relevez nombre d’entrées, durée, pic mémoire, fluidité et délai d’arrêt. Un lien physique ne doit être compté qu’une fois et une jonction ne doit pas être parcourue.
2. **Pause** : ouvrez Stockage, vérifiez qu’aucun dossier n’est scanné sans clic. Lancez une mesure, passez par Vue d’ensemble, réduisez puis restaurez la fenêtre. Testez Pause, Reprendre et Arrêter depuis une pause. L’inventaire interrompu doit rester lisible mais ne pas remplacer la dernière référence utilisable.
3. **Comparaison** : mesurez le même dossier avant et après ajout d’une copie. Vérifiez la variation et l’absence de faux doublon pour deux contenus de même taille. Modifiez une cible après la mesure ; le bouton Explorateur doit inviter à relancer. Vérifiez les filtres par extension, âge et taille et la remontée à la racine.
4. **Limites** : en compte standard, contrôlez les accès refusés et l’absence de nouvelle demande UAC. Sur un compte de test OneDrive, vérifiez que les éléments « en ligne uniquement » restent dans cet état avant et après analyse et recherche de doublons. Ne pas conclure à partir d’une jonction seule. Tester un disque amovible absent et un répertoire sans droits.
5. **Rapports** : dans Historique, préparez un ZIP. L’annulation ne doit créer aucun fichier. Après confirmation, comparez le seul fichier diagnostic.txt à l’aperçu. Vérifiez l’absence de chemin, nom d’utilisateur, description libre et empreinte de paquet, même si les journaux originaux en contiennent.

## Essais avec modifications, sur machine dédiée

**Depuis la 6.2 GitHub · session de jeu temporaire**

Sur un **compte jetable Windows 10 puis 11**, sans profil existant, relever les valeurs initiales et absentes, le plan d’alimentation et l’état des protections. Suivre [le parcours de session](session-jeu.md). Fermer le jeu avant de confirmer : aucune écriture attendue. Relancer le même programme, actualiser la liste et tester un profil. Réduire Sentinel, naviguer dans le moniteur puis fermer le jeu : vérifier le retour aux valeurs d’origine et la suppression du journal temporaire. Refaire le test avec **Terminer et restaurer**, puis en fermant Sentinel ; le jeu ne doit pas être arrêté.

Sur cette machine de test seulement, interrompre Sentinel pendant une partie. Au redémarrage, attendre une proposition de reprise, sans écriture spontanée. Modifier manuellement un réglage non concerné, restaurer, vérifier qu’il est conservé. Vérifier également l’absence de nom de jeu, chemin et PID dans le journal du profil et la trace de session. Tester un compte avec un profil permanent : la session ne doit pas écraser la sauvegarde. Ces essais ne sont pas exécutés sur le poste de développement.

- **Stockage** : créez un fichier texte sans valeur dans Téléchargements. Refusez puis confirmez son déplacement dans un dossier de test du même disque. Vérifiez l’absence d’écrasement et le refus après remplacement ou création d’un lien physique. Testez le recyclage et la restauration dans Windows. Avec une corbeille indisponible, contrôlez le refus et l’absence de suppression définitive. La validation GitHub utilise uniquement son propre fichier témoin de la machine jetable.

Utilisez une sauvegarde indépendante et un compte de test. Pour une VM, créez un instantané au préalable. Un PC physique est préférable pour vérifier les pilotes, la batterie et les changements de plan d’alimentation. Ne lancez pas la v4 en parallèle.

- **Profils**. Notez le plan actuel et les quatre valeurs du profil (voir `src/windows/optimization.rs`). Appliquez Jeu, Jeu + capture, Autonomie, puis Restaurer. Vérifiez le retour exact au point de départ. Répétez en modifiant un réglage depuis Windows entre les essais. Aucun conflit ne doit être écrasé silencieusement.
- **Démarrage**. Sur un compte jetable avec application personnelle compatible, relevez l’état de lancement, confirmez une désactivation, rouvrez la session et vérifiez le résultat dans Windows. Vérifiez que le programme n’est pas arrêté à la désactivation. Restaurez, puis vérifiez l’état initial et la commande inchangée. Répétez en modifiant l’état depuis Windows avant la restauration : aucune sauvegarde périmée ne doit pouvoir remplacer le nouveau choix.
- **Préférences du compte**. Dans **Profils → Options de maintenance**, ouvrez une préférence. Comparez les valeurs avant et après, annulez, puis testez une correction à la fois sur un compte jetable. Vérifiez la restauration après redémarrage de l’application, y compris si la valeur était absente. Ne pas utiliser un compte soumis à une stratégie d’entreprise.
- **Antivirus**. Avec Defender actif, lancez une analyse rapide après l’audit avancé. Vérifiez qu’aucune élévation supplémentaire n’est demandée par Sentinel. Comparez l’heure de fin et l’historique à Sécurité Windows. L’état inconnu, une erreur ou une analyse inachevée ne doivent pas être interprétés comme une absence de menaces. Aucune introduction de fichier malveillant n’est nécessaire.
- **Windows Update**. Vérifiez d’abord une seule mise à jour logicielle éligible. Pour un pilote, contrôlez la protection du système et vérifiez que le point récent est listé. Notez la version avant et après. Vérifiez les mises à jour différées en cas de redémarrage. Évitez les pilotes d’affichage ou de réseau sur une session distante.
- **Applications**. Dans une VM avec instantané, ouvrez Sentinel sans élévation. Gardez deux paquets de test obsolètes et cochez-en un seul. Vérifiez que seul celui-ci est demandé à WinGet. Recommencez en modifiant la version entre sélection et confirmation : l’entrée périmée doit être ignorée. Relancez avec un lot global. Vérifiez les codes par identifiant, les offres encore visibles et les reprises limitées. Distinguez les demandes Windows à l’ouverture de celles d’un éditeur. Redémarrez si demandé : la vue d’ensemble doit s’afficher, avec une proposition explicite de vérification. Vérifiez qu’une offre inchangée déjà tentée reste visible mais hors lots et hors sélection globale. Testez le réessai individuel, l’expiration et une nouvelle version.
- **Offres éditeurs**. Sur une machine de test non gérée, vérifiez l’identification d’une édition compatible et d’une édition incompatible. Vérifiez la source et la version proposées avant confirmation. Après une installation autorisée sur une copie de test, comparez le journal, la version Windows et la version affichée par l’application. Une annulation ou une incompatibilité WinGet ne doit pas déclencher un second installateur.
- **Passage des versions 5.3 à 5.5 vers la 5.7**. L’adresse de publication utilisée par ces versions redirige après le renommage du dépôt. Vérifiez le Setup téléchargé manuellement depuis la publication officielle, fermez Sentinel puis lancez-le. Laissez **Relancer Sentinel** cochée puis cliquez sur **Terminer**. Recommencez en décochant cette case : l’application doit rester fermée. Vérifiez que l’historique est conservé.
- **Depuis la 5.6**. Vérifiez l’absence d’offre pour la version courante. Lors de la publication d’une nouvelle version stable, vérifiez l’encart à l’ouverture, même après un redémarrage. Cliquez sur **Mettre à jour maintenant**. Un refus du Setup dans Windows doit laisser l’application ouverte ; un fichier altéré doit empêcher tout lancement. Après autorisation, vérifiez la fermeture de l’ancienne fenêtre, l’installation et la réouverture d’une seule fenêtre dans le compte initial, sans redémarrage du PC. Vérifiez la version, l’absence d’une nouvelle proposition identique et la conservation de l’historique et des profils. La nouvelle session peut demander ses propres droits de maintenance.
- **Tout corriger**. Le refus UAC ne doit modifier aucune préférence. Tester séparément l’absence de Defender actif, le refus sur stockage dégradé et le redémarrage en attente. Comparer le résultat à DISM, CBS et Sécurité Windows. Vérifier que les préférences du compte restent inchangées et que le choix d’analyse rapide dans Profils est respecté. Ne pas effectuer de maintenance sur le poste de développement.
- **Nettoyage**. Utilisez un compte jetable et des fichiers sans valeur. Vérifiez les catégories décochées, les fichiers de moins de sept jours, les fichiers modifiés après estimation et les fichiers verrouillés. Ne confirmez pas sur un compte contenant des données importantes.
- **Entretien**. Commencez par la vérification seule. Si une réparation est justifiée, comparez le résultat avec les journaux DISM et CBS. N’interrompez pas l’opération.
- **Désinstallation**. Restaurez le profil avant de retirer l’application. Testez le refus avec la fenêtre ouverte, la réinstallation par-dessus la même version, puis la désinstallation après fermeture. Vérifiez les raccourcis et les rapports conservés.

## Tests avec les sources sur Windows

Les tests classiques utilisent des données fictives et des dossiers temporaires. Sous Windows, ils vérifient aussi la connexion locale entre processus, le refus d’un fichier non signé et les allers-retours des préférences et de l’état du démarrage dans des sous-clés de test isolées, supprimées à la fin, sans changer les réglages réels. Les tests `live_` sont désactivés par défaut. Utilisez une VM jetable avec droits administrateur pour les commandes supplémentaires. Seul `live_catalog` demande une recherche Windows Update en ligne. Aucun de ces tests n’installe de pilote, ne lance de scan antivirus, ne nettoie un volume, ne répare Windows, ne modifie les profils ni ne crée de point de restauration.

```powershell
cargo test --locked
cargo test --locked windows::tests::live_storage -- --exact --ignored --nocapture
cargo test --locked live_overview -- --ignored --nocapture
cargo test --locked live_profiles -- --ignored --nocapture
cargo test --locked live_startup -- --ignored --nocapture
cargo test --locked live_diagnostics -- --ignored --nocapture
cargo test --locked live_component_analysis -- --ignored --nocapture
cargo test --locked live_volume_analysis -- --ignored --nocapture
cargo test --locked live_catalog -- --ignored --nocapture
cargo test --locked live_downloads -- --ignored --nocapture
cargo test --locked windows::vendor::live_signed_catalog -- --exact --ignored --nocapture
cargo test --locked windows::winget::live_vendor_prerequisites -- --exact --ignored --nocapture
cargo test --release --locked windows::drivers::live_signed_drivers -- --exact --ignored --nocapture
cargo test --locked live_defender -- --ignored --nocapture
```

`live_storage` lit les capacités locales et crée uniquement dans un répertoire NTFS temporaire une jonction, un fichier compressé, un chemin long et 1 000 petits fichiers témoins. `live_downloads` vérifie le Setup 5.2 et un CAB Ethernet officiel dans un répertoire temporaire, sans exécution. Le dernier contrôle suppose un Defender actif, lisible par le compte utilisé. Pour un signalement, relevez l’action, l’heure, le code Windows et le titre du contrôle. Relisez et expurgez les rapports avant de les transmettre.

Depuis la 5.7, `live_signed_catalog` vérifie le [catalogue public](catalogue.md), télécharge et contrôle les paquets éditeurs puis les supprime, sans les lancer. `live_vendor_prerequisites` suppose WinGet officiel sans épinglage et au moins un produit reconnu sur la VM, par exemple Git x64. Il vérifie la lecture sans accepter les accords du Store et le refus du relais sur une machine gérée. `live_signed_drivers` vérifie les archives, le contenu des INF et leurs signatures Windows, sans les installer. Ces contrôles dépendent des sources publiques : prévoir plus de 1 Go de trafic en tout et plusieurs Go libres pour l’extraction.

## Validation dans le cloud

Le [workflow Windows](../.github/workflows/validation-windows.yml) est manuel, sans publication de version. On peut le déclencher depuis l’onglet Actions sur la révision à vérifier ou avec `gh workflow run validation-windows.yml --ref main`. Vérifiez toujours le commit associé à l’exécution.

- Les deux tâches utilisent des VM Windows Server 2025 x64 jetables. La compatibilité v4 vérifie PowerShell 5.1, le dashboard et les dépendances npm. La tâche native vérifie Rust, les fournisseurs Windows et les requêtes de lecture. DISM peut différer son analyse si Windows demande un redémarrage.
- La tâche native vérifie également l’accès aux publications de GitHub par identifiant de dépôt et le téléchargement d’un Setup de référence sans l’exécuter. Elle compile en MSVC, vérifie le contenu de l’installateur, installe silencieusement sur la VM, compare les exécutables, installe successivement les versions officielles 5.7.0, 5.8.0, 5.9.0, 6.0.0, 6.0.1, 6.1.0, 6.2.0, 6.3.0, 6.4.0 et 6.5.0 après vérification de leurs empreintes, teste la mise à jour intégrée pendant que la fenêtre est ouverte et exige une nouvelle fenêtre réactive, y compris après réduction et restauration. Elle installe aussi le Setup officiel 5.4.0 après contrôle de son empreinte et parcourt l’assistant de mise à niveau jusqu’à la relance. La VM vérifie la version et la désinstallation dans chaque parcours. Le mode silencieux `/S` ne doit pas ouvrir l’interface. L’artefact de test `Sentinel-Windows-x64` contient le Setup, le ZIP et leurs empreintes pendant sept jours. Le test de recherche Windows Update n’exécute pas de mise à jour : s’il trouve WinGet, il demande sa version et la liste, sans accepter les accords.
- La mise à niveau depuis 5.9.0 contrôle deux cas de fichier occupé sur la VM. Avec le fichier de l’application maintenu ouvert sans partage en écriture, le Setup doit signaler le blocage avant toute modification et conserver l’empreinte et la version précédentes. Avec une libération 2,2 secondes après la fermeture de la fenêtre, il doit poursuivre seul et relancer exactement une fenêtre. L’attente du Setup est limitée à 15 secondes pour la fenêtre et le fichier ensemble ; il ne termine aucun processus utilisateur.
- Une troisième tâche isolée sur Linux, sans copie du code source ni droits de publication de release, vérifie les empreintes des fichiers récupérés après validation. Sur la branche main du dépôt d’origine, elle atteste leur provenance via [GitHub et Sigstore](https://docs.github.com/en/actions/concepts/security/artifact-attestations). Pour vérifier un fichier, utiliser `gh attestation verify FICHIER -R mathmart-AI/Sentinel --signer-workflow mathmart-AI/Sentinel/.github/workflows/validation-windows.yml --source-digest COMMIT --deny-self-hosted-runners` en remplaçant COMMIT par la révision complète du tag. Ce n’est pas une signature Authenticode et cela ne garantit pas le fonctionnement sur chaque PC.
- Les tests sur Linux (Codex Cloud) ou macOS vérifient la logique portable et les rendus simulés. Ils ne remplacent ni les API Windows ni un test sur un Windows 10/11 avec un vrai GPU. L’acceptation ou le refus interactif de l’UAC et les opérations de maintenance avec modification restent à tester manuellement sur un compte dédié.

## Résultats de la 5.7.0

- [Exécution Windows, commit `62e3f02d`](https://github.com/mathmart-AI/Sentinel/actions/runs/51201184649) : 118 tests natifs réussis. Les 14 essais hors suite standard incluent 12 contrôles Windows lancés séparément ; les deux autres nécessitent des fichiers de test. Compatibilité v4, installation, réinstallation, désinstallation, relance depuis la 5.6 et assistant depuis la 5.4 validés.
- [Catalogue contrôlé](https://github.com/mathmart-AI/Sentinel/actions/runs/51199752489) : Windows a téléchargé et contrôlé dix paquets d’applications et huit composants de pilotes, sans les installer. La VM de validation applique des stratégies Windows Update : le test a confirmé que le relais éditeur y est désactivé. Les contrôles de ces téléchargements ne prouvent pas qu’un logiciel tiers s’installera sur un poste particulier.
- [Attestation du Setup et du ZIP](https://github.com/mathmart-AI/Sentinel/attestations/85499893) : la provenance GitHub est distincte de la signature Windows. La [release 5.7.0](https://github.com/mathmart-AI/Sentinel/releases/tag/v5.7.0) ne possède pas de certificat Authenticode.

## Dépendances et livraison

Audit du 22 décembre 2026 avec `cargo audit` sur le fichier verrouillé, cible x86_64 Windows. Vérifiez à nouveau les avis avant toute diffusion. L’audit signale trois avertissements pour cette résolution.

- [RUSTSEC-2026-0206](https://rustsec.org/advisories/RUSTSEC-2026-0206.html) et [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html) concernent `rustybuzz` et `ttf-parser`, dépendances indirectes non maintenues du rendu graphique. Les SVG utilisés sont intégrés dans le binaire. Surveillez les futures mises à jour d’iced, des bibliothèques de polices et de resvg.
- [RUSTSEC-2026-0253](https://rustsec.org/advisories/RUSTSEC-2026-0253.html) concerne `lru` 0.16.4. Présent dans le verrou via le moteur de rendu WGPU optionnel, il n’apparaît pas dans les dépendances de compilation et d’exécution pour les cibles Windows x64 GNU et MSVC. Le rendu logiciel tiny-skia est utilisé. Réévaluez cet avis en cas de changement de fonctionnalités.

```sh
cargo audit --target-os windows --target-arch x86_64
cargo tree --locked --target x86_64-pc-windows-msvc --edges normal,build -i lru
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i lru
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i rustybuzz
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i ttf-parser
```

La commande de fabrication en mode `--verify` vérifie les en-têtes PE, les niveaux d’exécution des manifestes et compare l’exécutable et les notices extraits au contenu de la compilation. L’enveloppe NSIS est une application 32 bits qui exige une machine x64. Le programme qu’elle installe est en 64 bits. Ces contrôles ne prouvent pas la compatibilité des services Windows. Avant une diffusion publique, validez les parcours sur Windows, examinez les licences, signez l’application et l’installateur avec un certificat approprié et recalculez l’empreinte sur le fichier signé.
