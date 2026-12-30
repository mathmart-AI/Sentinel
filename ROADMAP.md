# Feuille de route de Sentinel

**[Dernière version stable](https://github.com/mathmart-AI/Sentinel/releases/latest)** · Cible : Windows 10 et 11 x64. Le calendrier initial est conservé comme référence. Voir les [notes de publication](https://github.com/mathmart-AI/Sentinel/releases) pour les fonctions livrées en avance.

[Suivi des jalons](https://github.com/mathmart-AI/Sentinel/milestones) · [Tickets de planification](https://github.com/mathmart-AI/Sentinel/issues?q=is%3Aissue%20label%3Aroadmap) · [Wiki](https://github.com/mathmart-AI/Sentinel/wiki) · [Décisions sur le moniteur](docs/moniteur.md)

**Guides des versions 5.8 à 6.2** · [Stockage](docs/stockage.md) · [Nettoyage](docs/nettoyage.md) · [Applications](docs/applications.md) · [Moniteur](docs/moniteur.md) · [Jeux](docs/session-jeu.md) · [Vérifications sur PC](docs/validation-windows.md)

**À venir en v7** · [Thème Verre fumé](#v7--thème-verre-fumé) · [Maquette et intégration dans Iced](docs/verre-fume.md)

## Calendrier 6.4 à 7.0

**[6.5 · Benchmark](docs/benchmark.md)** pour l’édition complète GitHub. L’[édition de diagnostic Microsoft Store](https://apps.microsoft.com/detail/9ndd7xbrxpg6) suit son propre calendrier. À partir de la 6.6, les dates sont des cibles en heure suisse, pas des annonces de publication.

| Version | Début | Fin incluse | Résultat visé |
| --- | --- | --- | --- |
| [6.4 · Veille et alertes](https://github.com/mathmart-AI/Sentinel/issues/29) | 28/12/2026 | 28/12/2026 | [Livrée le 28 décembre](https://github.com/mathmart-AI/Sentinel/releases/tag/v6.4.0) : alertes d’espace disque et veille facultative. |
| [6.5 · Benchmark WinSAT et historique avant/après](https://github.com/mathmart-AI/Sentinel/issues/33) | 30/12/2026 | 30/12/2026 | Épingler une mesure de référence et comparer les scores après un changement, même après redémarrage. |
| [6.6 · Séries de mesures et export CSV](https://github.com/mathmart-AI/Sentinel/issues/37) | 01/02/2027 | 26/02/2027 | Distinguer une variation normale d’un changement répété et vérifier le retour après restauration. |
| [6.7 · Démarrage et impact des applications](https://github.com/mathmart-AI/Sentinel/issues/38) | 01/03/2027 | 26/03/2027 | Suivre les démarrages comparables et identifier les applications qui retardent la disponibilité du PC. |
| [6.8 · Fichiers cloud et entretien planifié](https://github.com/mathmart-AI/Sentinel/issues/39) | 29/03/2027 | 30/04/2027 | Libérer uniquement la copie locale des fichiers synchronisés et programmer un entretien sur demande. |
| [6.9 · Stabilité et préparation de la v7](https://github.com/mathmart-AI/Sentinel/issues/40) | 03/05/2027 | 28/05/2027 | Mesurer les ressources au repos, fiabiliser les historiques et préparer la migration de l’interface. |
| [7.0 · Nouvelle interface et thème Verre fumé](https://github.com/mathmart-AI/Sentinel/issues/35) | 31/05/2027 | 23/07/2027 | Personnaliser la vue d’ensemble et la navigation, avec un quatrième thème facultatif et accessible. |

```mermaid
gantt
    title Sentinel · deuxième cycle · fenêtres indicatives
    dateFormat YYYY-MM-DD
    axisFormat %d/%m
    section Suivi
    6.4 Veille et alertes   :done, v64, 2026-12-28, 2026-12-29
    section Performances
    6.5 Benchmark           :done, v65, 2026-12-30, 2026-12-31
    6.6 Séries et CSV       :active, v66, 2027-02-01, 2027-02-27
    6.7 Démarrage           :v67, 2027-03-01, 2027-03-27
    section Entretien
    6.8 Cloud et entretien  :v68, 2027-03-29, 2027-05-01
    section Interface
    6.9 Stabilisation       :v69, 2027-05-03, 2027-05-29
    7.0 Nouvelle interface  :v70, 2027-05-31, 2027-07-24
```

## Calendrier initial

Les six lots suivants ont été livrés en avance. Leurs fenêtres d’origine sont archivées pour référence ; elles ne s’ajoutent pas au planning actif.

Les dates sont des fenêtres de travail indicatives, en heure suisse. Elles comprennent conception, développement et validation. Une version n’est publiée qu’après validation. Les correctifs urgents de la stable passent avant ce calendrier.

```mermaid
gantt
    title Sentinel · premier cycle 2027
    dateFormat YYYY-MM-DD
    axisFormat %d/%m
    section Espace disque
    5.8 Stockage                   :done, v58, 2027-01-04, 2027-02-13
    5.9 Nettoyage                  :done, v59, 2027-02-15, 2027-03-13
    section Outils
    6.0 Applications               :done, v60, 2027-03-15, 2027-04-17
    6.1 Moniteur                   :done, v61, 2027-04-19, 2027-05-22
    section Suivi
    6.2 Jeu                        :done, v62, 2027-05-24, 2027-06-26
    6.3 Chronologie                :done, v63, 2027-06-28, 2027-07-24
```

| Version | Début | Fin visée incluse | Résultat pour l’utilisateur |
| --- | --- | --- | --- |
| [5.8 · Stockage et espace disque](https://github.com/mathmart-AI/Sentinel/issues/1) | 04/01/2027 | 12/02/2027 | Identifier les fichiers qui prennent de la place, puis choisir quoi déplacer ou mettre à la corbeille. |
| [5.9 · Nettoyage ciblé](https://github.com/mathmart-AI/Sentinel/issues/2) | 15/02/2027 | 12/03/2027 | Récupérer de l’espace sans effacer de données personnelles ni de sessions. |
| [6.0 · Applications et désinstallation](https://github.com/mathmart-AI/Sentinel/issues/3) | 15/03/2027 | 16/04/2027 | Retrouver les logiciels installés et comprendre ce qu’un retrait va changer. |
| [6.1 · Moniteur matériel](https://github.com/mathmart-AI/Sentinel/issues/4) | 19/04/2027 | 21/05/2027 | Suivre le PC en direct sans logiciel tiers obligatoire. |
| [6.2 · Jeu et performances mesurées](https://github.com/mathmart-AI/Sentinel/issues/5) | 24/05/2027 | 25/06/2027 | Comparer une session de jeu avant et après un profil, et restaurer l’état initial. |
| [6.3 · Chronologie et restauration](https://github.com/mathmart-AI/Sentinel/issues/6) | 28/06/2027 | 23/07/2027 | Comprendre ce qui a changé avant un incident et savoir ce qu’il est possible d’annuler. |

## Pourquoi cet ordre ?

Le premier livrable est **une analyse en lecture seule** : comprendre où est l’espace avant de proposer de le libérer. Le nettoyage et l’inventaire reprendront cette mesure. Le moniteur fournit les mesures pour comparer les profils de jeu. La chronologie réunira ensuite les résultats. Si la charge dépasse la fenêtre prévue, décaler les fonctions facultatives plutôt que les contrôles de sécurité.

### 5.8 · Stockage et espace disque

- Lister les volumes et scanner un disque ou un dossier sans bloquer la navigation : progression, pause, arrêt, accès refusés et résultats partiels visibles.
- Afficher une arborescence triée, une carte proportionnelle, les 100 fichiers les plus lourds et des filtres par extension, âge et taille. Distinguer taille logique et espace alloué.
- Comparer deux photos locales de l’occupation et repérer les doublons par taille, empreinte puis comparaison octet par octet. Ne jamais présélectionner la dernière copie.
- Avant action, revérifier identité et date, montrer les chemins et la taille, refuser les zones protégées et les changements de cible. Ouvrir, déplacer ou envoyer à la corbeille après confirmation ; aucun repli sur la suppression définitive.
- Préparer un ZIP de diagnostic expurgé sur demande, avec aperçu local et sans envoi automatique.

**Recette :** Disque NTFS de test, SSD et HDD, liens physiques et jonctions, fichiers compressés, OneDrive non hydraté, chemin long, cible remplacée, corbeille indisponible. Mesurer durée, pic mémoire, annulation et espace réellement libéré.

### 5.9 · Nettoyage ciblé

- Étendre le périmètre actuel de Temp et des caches Chrome/Edge aux profils multiples et à Firefox, Brave et Vivaldi. Étudier les miniatures et les temporaires système séparément.
- Réutiliser le moteur de mesure 5.8. Montrer taille, ancienneté, exclusions et gain réel par catégorie ; conserver sept jours par défaut pour les temporaires.
- Préserver les cookies, mots de passe, profils, sauvegardes de jeux et caches de shaders par défaut. Ne pas purger AppData en bloc ni fermer d’application.
- Si des règles distantes sont utiles, définir un format signé distinct. Seules des catégories connues localement peuvent être activées ; aucun chemin ou script distant.

**Recette :** Comparer l’estimation et l’exécution sur des profils factices. Fichiers récents, liés, verrouillés, modifiés ou inaccessibles : ignorer et expliquer. Vérifier la conservation des sessions.

### 6.0 · Applications et désinstallation

- Rapprocher logiciels classiques, applications du Store et WinGet en conservant les éditions, architectures et installations utilisateur ou machine distinctes. Signaler les versions incertaines.
- Afficher éditeur, version, taille mesurée ou estimée, emplacement et provenance. Proposer l’ajout explicite des applications portables.
- Préparer les réparations et désinstallations par lot via des mécanismes reconnus. Prévisualiser les effets, signaler les fichiers occupés et contrôler le résultat par logiciel.
- Afficher les restes probables séparément après action ; aucune exécution arbitraire issue du registre ni suppression automatique de composants partagés.

**Recette :** Cas x86 et x64 côte à côte, application ouverte, installateur interactif, redémarrage demandé, erreur partielle et annulation de lot. Contrôler qu’un second inventaire reflète l’état réel.

### 6.1 · Moniteur matériel

**Édition GitHub 6.1.0** · [Moniteur et essais A/B](docs/moniteur.md), [estimation des caches sur trois durées](docs/nettoyage.md) et [premier volet des bibliothèques de jeux](docs/stockage.md). Les profils par jeu et les mesures de FPS restent distincts. La recette sur PC client reste ouverte.

[Recette matérielle](docs/validation-windows.md) · [Guide des mesures et limites](docs/moniteur.md).

- Mesurer CPU, mémoire, disques et réseau avec les API Windows. Afficher GPU et mémoire vidéo lorsque le pilote les fournit.
- Tracer les courbes et le maximum récent par composant, horodater chaque valeur et expliciter les mesures indisponibles ou périmées.
- Étudier températures, ventilateurs, santé des disques et batterie. Garder HWiNFO optionnel, sous réserve de licence et sans lancement forcé.
- Limiter la charge, suspendre la collecte lorsque la vue n’est pas visible, sauf pendant un essai demandé. Ne pas demander une élévation supplémentaire pour les courbes de base.
- Préparer les comparaisons de la 6.2 : deux essais de même durée, moyennes et pics locaux, sans attribuer des FPS à la charge GPU.

**Recette :** Comparer au Gestionnaire des tâches sur PC fixe et portable, GPU intégré et dédié, avec et sans fournisseur de capteurs. Vérifier veille, reprise, perte du fournisseur, consommation et mémoire sur une heure.

### 6.2 · Jeu et performances mesurées

**Édition GitHub 6.2.0** · [Comparaison de deux captures PresentMon](docs/temps-image.md) dans le moniteur, [profil temporaire](docs/session-jeu.md) et [copies locales de parties](docs/parties.md). Ces fonctions ne changent pas le MSIX soumis.

- Inventorier les bibliothèques de jeux choisies et leur occupation. Confier les déplacements au lanceur compatible.
- Choisir une fenêtre de jeu sur activation explicite. Restaurer les réglages du compte à la sortie et proposer une reprise en cas d’arrêt inattendu.
- Importer deux CSV PresentMon pour la comparaison facultative des temps d’image et des FPS. Afficher méthode, durée, percentiles et limites de comparaison.
- Copier les sauvegardes locales reconnues, comparer le contenu puis restaurer à part. La synchronisation cloud reste sous le contrôle du joueur et du lanceur.

**Recette :** Deux sessions comparables, jeu inconnu, échec de mesure et interruption brutale. Contrôler la restauration des réglages et des sauvegardes sur jeu de test ; aucune diminution des protections Windows.

### 6.3 · Chronologie et restauration

**Édition GitHub 6.3.0** · [Températures et applications](docs/activite.md) en direct et sur sept jours sur activation, [chronologie locale](docs/chronologie.md), [centre de restauration](docs/restauration.md) et [réseau et support Windows](docs/reseau-support.md). La recette sur PC client reste ouverte.

- Regrouper erreurs Windows, pilotes, mises à jour, profils et mesures de stockage dans une chronologie locale. Distinguer corrélation et cause confirmée.
- Lister les actions réversibles avec sauvegarde disponible, aperçu et vérification après restauration. Expliquer les actions irréversibles.
- Ajouter des diagnostics réseau en lecture seule et des indications d’état de prise en charge selon l’édition de Windows, la build et les informations disponibles sur les mises à jour étendues.
- Réutiliser l’export expurgé pour partager une période choisie sans envoyer de données en arrière-plan.

**Recette :** Rejouer des événements artificiels avec fuseaux horaires distincts, sources absentes, conflits de restauration et sauvegarde manquante. Vérifier qu’aucun événement Windows n’est effacé.

### [6.4 · Veille et alertes](https://github.com/mathmart-AI/Sentinel/issues/29)

**[Édition GitHub 6.4.0](docs/veille.md)** · Ce lot ouvre le deuxième cycle. La veille de l’édition complète est indépendante de la certification du Store.

- Vérifier la dernière stable pendant les sessions longues, en respectant le choix « Plus tard » pendant 24 h et en espaçant les tentatives hors ligne.
- Sur activation, signaler un manque d’espace sur les disques fixes et proposer une icône près de l’horloge, sans installer, nettoyer ni démarrer de service.
- Tester la mise à niveau depuis la 6.3.0 et le retour à l’application réduite, sans perdre les opérations en cours.

### [6.5 · Benchmark WinSAT et historique avant/après](https://github.com/mathmart-AI/Sentinel/issues/33)

**En développement · ticket #33.** Dans l’édition complète, conserver une mesure de référence et vérifier ce qui change après une optimisation, même si le PC a redémarré.

- **Avant.** Dans l’onglet **Benchmark**, consulter le dernier bilan disponible ou lancer `winsat formal` après confirmation. Indiquer la charge et les droits requis. Épingler un résultat valide comme référence A.
- **Après.** Retrouver A et les réglages effectivement modifiés. Lancer un second essai B sur demande, puis afficher les deux scores et l’écart en points pour l’indice WinSAT, le processeur, la mémoire, le disque principal et le graphisme du bureau.
- **Historique.** Garder les essais datés sur le PC, par compte. Permettre de choisir deux mesures, de revoir le profil associé et d’effacer des entrées. Signaler les changements de matériel, de pilote, de version de Windows, d’alimentation ou de charge de fond. Masquer les écarts non comparables et expliquer pourquoi.
- **Lecture des scores.** Garder l’indice de santé de Sentinel séparé. Sur Windows 10 et 11, exclure des comparaisons [le score 3D de WinSAT](https://learn.microsoft.com/fr-fr/windows/win32/winsat/win32-winsat), qui ne mesure plus les performances en jeu. Pour les FPS et les temps d’image, renvoyer au [comparatif PresentMon](docs/temps-image.md).

**Recette sur Windows 10 et 11 x64.** Vérifier la reprise après redémarrage, une hausse, une baisse et un changement de disque. Si WinSAT manque, si l’élévation est refusée ou si Windows renvoie un ancien bilan, conserver A sans créer de faux résultat B.

### 6.6 · Séries de mesures et export CSV

Comparer plusieurs passages par profil (médiane et dispersion), puis effectuer un troisième relevé après une restauration confirmée. Montrer les réglages effectivement rétablis. Prévisualiser et exporter les essais choisis sans nom de compte, identifiant du PC ni chemin personnel. [Recette #37](https://github.com/mathmart-AI/Sentinel/issues/37).

### 6.7 · Démarrage et impact des applications

Suivre la durée de démarrages comparables avant et après un changement confirmé. Séparer démarrage complet, démarrage rapide et sortie de veille. Ne pas attribuer une durée globale à une application sans mesure spécifique. Garder la restauration accessible. [Recette #38](https://github.com/mathmart-AI/Sentinel/issues/38).

### 6.8 · Fichiers cloud et entretien planifié

Distinguer copie locale et fichier en ligne. Passer par le fournisseur compatible après vérification et accord, sans supprimer le fichier distant. L’entretien planifié est désactivé par défaut ; montrer son périmètre et permettre de le suspendre ou de le retirer. [Recette #39](https://github.com/mathmart-AI/Sentinel/issues/39).

### 6.9 · Stabilité et préparation de la v7

Mesurer démarrage, mémoire, réactivité et charge au repos avant la refonte. Contrôler reprise des préférences, historiques, sauvegardes et parcours accessibles au clavier dans les deux éditions. [Recette #40](https://github.com/mathmart-AI/Sentinel/issues/40).

## 7.0 · Nouvelle interface

Revoir l’accueil avec des widgets personnalisables, la navigation latérale et les graphiques. Proposer des parcours simple et expert, des notifications réglables et des transitions discrètes. Préserver les confirmations, les états en cours et les différences entre éditions. Le nouveau thème reste un choix indépendant de cette refonte.

## v7 · Thème Verre fumé

**[Ticket de suivi #35](https://github.com/mathmart-AI/Sentinel/issues/35) · Quatrième thème facultatif de la 7.0.** Proposer un quatrième choix dans **Apparence**. L’utilisateur peut passer du thème actuel à Verre fumé pendant un diagnostic, retrouver sa sélection à la relance et revenir à Système, Clair ou Sombre à tout moment.

![Maquette de l’accueil Verre fumé avec indice de santé, courbe du processeur, stockage et indice WinSAT fictifs](docs/images/7.0/verre-fume.svg)

[Télécharger la maquette interactive](https://github.com/mathmart-AI/Sentinel/raw/refs/heads/main/docs/verre-fume.html) · [Source HTML](docs/verre-fume.html) · [Plan d’intégration et recette Windows](docs/verre-fume.md)

- **Interface.** Reprendre les surfaces graphite, les accents ivoire, les raccourcis et les cartes adaptatives. Garder les libellés, les alertes et les confirmations lisibles dans les deux éditions.
- **Intégration.** Simuler le verre avec les composants Rust et Iced. Prévoir un fond opaque et des transitions réduites selon les préférences Windows. Conserver les réglages système et les opérations en cours.
- **Recette.** Vérifier au clavier la fenêtre minimale, la mise à l’échelle, les contrastes et la consommation au repos sur Windows 10 et 11 x64. Tester aussi la migration des préférences et le retour aux trois thèmes actuels.

La maquette fonctionne hors ligne avec des données fictives. Son écran [Benchmark](https://github.com/mathmart-AI/Sentinel/issues/33) illustre la comparaison avant et après optimisation. Ce chantier garde son calendrier propre.

## Règles communes de livraison

- Navigation et réduction possibles pendant une analyse. Pas de maintenance ni de téléchargement d’un installateur au démarrage sans accord.
- Une mesure absente est inconnue, pas nulle. Conserver les protections Windows et ne jamais contourner une demande d’autorisation.
- Prévisualiser les effets d’une action, confirmer les changements, mesurer le résultat et conserver une voie de restauration quand elle existe. Une mise à la corbeille n’est pas un gain immédiat d’espace libre.
- Pour l’édition complète : CI, tests natifs, installation, mise à niveau depuis la stable précédente, relance et provenance sur Windows Server 2025 x64 avant publication. La recette complémentaire sur PC Windows 10 et 11 est réalisée par le propriétaire après publication. Une VM Windows Server ne remplace pas ces essais. Voir [la recette](docs/validation-windows.md).
- Pour une stable : Setup x64, ZIP contenant le même Setup, empreintes, provenance, essai depuis la version précédente et contrôle du canal GitHub. [Mode opératoire](docs/publication.md).
- Pas de nettoyage général du registre, d’arrêt automatique de services ni de promesse de gain en FPS.

## Maintenir le calendrier

Les tickets portent le détail d’avancement ; les [releases](https://github.com/mathmart-AI/Sentinel/releases) font foi pour ce qui a été livré. Pour décaler un lot, modifier le tableau et le diagramme (fin exclusive pour la frise, donc le lendemain de la fin incluse), puis les jalons, les textes des tickets et le wiki.

[L’outil de synchronisation](tools/roadmap.py) reprend les dates des deux tableaux pour les treize tickets déjà liés au projet de l’équipe. Sans option, il reste entièrement local. Les deux autres modes nécessitent GitHub CLI récent avec accès au projet : lecture pour `--check`, écriture pour `--apply`. Aucune clé à stocker dans ce dépôt.

```sh
python3 tools/roadmap.py
python3 tools/roadmap.py --check
# Seulement après avoir relu les changements :
python3 tools/roadmap.py --apply
```

`--check` renvoie un code non nul si des écarts subsistent ou si la lecture échoue. `--apply` écrit uniquement les champs **Début** et **Fin prévue** différents sur les treize tickets et nomme le projet s’il porte encore le titre par défaut. Il ne change ni visibilité, ni rôle, ni statut, ni contenu des tickets. Dans la vue **Calendrier 2027**, choisir ces deux champs comme début et fin et enregistrer les réglages de la vue si nécessaire.
