# Verre fumé pour Sentinel v7

**Proposition pour Windows 10 et 11 x64** · [Feuille de route](../ROADMAP.md#v7--thème-verre-fumé) · [Avancement et critères de livraison](https://github.com/mathmart-AI/Sentinel/issues/35)

Le thème doit rendre immédiatement visibles l’état du PC et l’action disponible. L’utilisateur choisit **Apparence → Verre fumé** sans quitter son écran. Les trois apparences actuelles restent disponibles et **Système** reste le choix par défaut.

![Aperçu de la maquette avec une jauge de santé, la charge du processeur, le stockage et le dernier indice WinSAT](images/7.0/verre-fume.svg)

## Essayer la maquette

[Télécharger le fichier autonome](https://github.com/mathmart-AI/Sentinel/raw/refs/heads/main/docs/verre-fume.html) ou ouvrir [verre-fume.html](verre-fume.html) depuis une copie du dépôt. Sur GitHub, utiliser **Download raw file** puis ouvrir le fichier dans un navigateur récent. Il fonctionne hors ligne avec JavaScript activé. Les chiffres et le compte sont fictifs. Fermer la page efface les choix de la simulation.

| Écran | Manipulation | Résultat à observer |
| --- | --- | --- |
| Accueil | Passer de Processeur à Mémoire, GPU ou Disque, puis de 1 à 15 minutes. | La courbe et les valeurs changent dans la même carte. La jauge de santé reste distincte du score WinSAT. |
| Benchmark | Choisir le 30 puis le 22 décembre. | Les scores avant et après et les écarts en points changent ensemble. |
| Historique | Filtrer sur Benchmark, puis ouvrir une mesure. | On retrouve la comparaison de la session sélectionnée. |
| Profils | Simuler Autonomie ou Bureau léger, puis Équilibré. | Le fond devient opaque puis retrouve le rendu choisi. Aucun profil du PC n’est appliqué. |
| Apparence | Utiliser le bouton en bas de la maquette ou le raccourci à curseurs. | Comparer Verre fumé et Opaque. La touche Échap ferme le panneau. |

Les quatre écrans illustrent le style. En production, la navigation conserve toutes les rubriques permises par l’édition installée. Les données WinSAT dépendent du [ticket #33](https://github.com/mathmart-AI/Sentinel/issues/33), dont la livraison reste indépendante de la v7. Masquer le raccourci si la fonction est absente. Si elle est disponible sans résultat, afficher « Aucune mesure » et ne calculer aucun écart.

## Repères visuels

| Élément | Valeurs de départ | Usage |
| --- | --- | --- |
| Fenêtre | Graphite `#23211F` à `#474440`, fond opaque | Simuler la profondeur avec un dégradé et une lumière diffuse interne. Le décor extérieur de la maquette reste illustratif. |
| Cartes | Fond `#3D3936`, reflet blanc à 6 %, filet clair de 1 px, rayon de 20 px | Limiter les reflets sous les textes. Conserver 12 px entre cartes et 16 à 20 px à l’intérieur. |
| Texte | Principal `#FFFAF2`, secondaire `#D1CBC3` | Garder la police de Sentinel. Aligner les colonnes de chiffres et séparer visuellement les unités. |
| Sélection | Ivoire `#F6EED9`, encre `#252220` | Mettre en avant la sélection et une seule carte principale. Distinguer une alerte par son libellé, son icône et sa couleur métier. |
| Mouvement | Translation de 6 à 9 px avec fondu, 250 à 400 ms. Appui à 96 % de la taille initiale. | Animer les changements de vue, garder la navigation fixe et arrêter toute animation à la fin de la transition. |

À **1 150 × 775**, laisser environ deux tiers de la grille à la mesure sélectionnée et le dernier tiers au stockage et au bilan. À **880 × 580**, replier les cartes selon la largeur réellement disponible, réduire les marges et permettre le défilement du contenu. Garder les groupes Système, Gestion et Outils, ainsi qu’un accès nommé aux destinations. Les raccourcis illustrés complètent la navigation.

## Ordre d’intégration dans Rust et Iced

1. **Distinguer le choix du rendu.** Dans [appearance.rs](../src/appearance.rs), proposer `Appearance::SmokedGlass` avec le code `3`. Étendre `ALL`, `Display`, `code`, `from_code` et les tests. Conserver Système `0`, Clair `1`, Sombre `2` et le repli Système pour un code inconnu. Réutiliser `Message::Appearance` dans [ui.rs](../src/ui.rs) et [app.rs](../src/app.rs). Une sélection ne déclenche aucun travail de maintenance.
2. **Conserver la préférence locale.** Réutiliser `AppearanceV1` dans [windows/appearance.rs](../src/windows/appearance.rs). L’édition complète utilise `HKCU\Software\SentinelMaintenance`, l’édition Store utilise ses paramètres locaux. Si l’écriture échoue, appliquer le choix pour la session et le signaler. Un repli temporaire vers un fond opaque conserve la préférence sauvegardée.
3. **Étendre la palette.** Aujourd’hui, `palette::theme(bool)` et `Tone::get` distinguent uniquement clair et sombre. Résoudre explicitement une variante Verre fumé dans [app.rs](../src/app.rs) et [ui/palette.rs](../src/ui/palette.rs). Partager les couleurs par rôle entre cartes, navigation, boutons, champs, états désactivés et confirmations ouvertes. Utiliser les dégradés, bordures et ombres d’Iced. Le flou natif du bureau reste une étude séparée. Le fichier HTML sert de référence visuelle et reste hors du binaire.
4. **Commencer par l’accueil.** Remplacer les couleurs fixes du bandeau et de la jauge de [ui/home.rs](../src/ui/home.rs). Réutiliser les résultats déjà mesurés et les tracés Canvas de [ui/monitor.rs](../src/ui/monitor.rs). Indiquer les données absentes ou périmées, sans les remplacer par zéro. Ne lancer ni collecte permanente ni WinSAT au changement d’apparence.
5. **Étendre aux écrans autorisés.** Tester les cartes denses, listes, profils, historique et confirmations. Conserver les filtres de [store.rs](../src/store.rs) pour chaque destination et action. L’édition de diagnostic reste en lecture seule. La maquette ne justifie aucun ajout de Profil, Historique ou Benchmark à cette édition.

### Quand réduire les effets

Respecter les préférences Windows et les effets des [profils](../src/profiles.rs). En contraste élevé, privilégier les couleurs de contraste du système. Si la transparence est désactivée, utiliser des surfaces pleines. Si les animations sont désactivées, changer de vue immédiatement. Ne jamais réactiver ces effets dans Windows. Réévaluer le rendu après restauration du profil sans écraser le choix de l’utilisateur.

## Validation avant livraison

| Contrôle | Critère de réussite |
| --- | --- |
| Migration et relance | Tester les codes 0 à 3, une valeur inconnue et l’échec d’écriture dans les deux éditions. Une préférence 6.x reste identique après mise à niveau. |
| Opération en cours | Changer d’apparence pendant un diagnostic puis avec une confirmation ouverte. Conserver la page, les sélections, le travail, sa progression et l’annulation. Aucun nouveau journal d’action ni demande d’élévation. |
| Contrastes et clavier | Étendre les tests de palette aux fonds composés les plus clairs et les plus sombres. Viser au moins 4,5:1 pour les textes et 3:1 pour les contours des champs et le focus. Tester Tab, Maj+Tab, Entrée et Échap. |
| Fenêtre et écrans | Sur Windows 10 et 11 x64, vérifier les deux tailles de référence à 100 %, 125 %, 150 % et 200 % lorsque l’écran le permet. Déplacer la fenêtre entre deux écrans. Aucun bouton tronqué ou inaccessible. |
| Ressources | Sur le même poste, comparer Sombre et Verre fumé au repos puis dans le Moniteur avec le même échantillonnage. Relever CPU, mémoire et fluidité pendant cinq minutes par scénario. Vérifier l’arrêt des animations et l’absence de rafraîchissement continu au repos. |
| Retour arrière | Repasser à Système, Clair ou Sombre pendant un essai. Confirmer que le travail continue, que la relance conserve le thème choisi et que les réglages Windows sont inchangés. |

Joindre au [ticket v7](https://github.com/mathmart-AI/Sentinel/issues/35) les résultats par édition et les captures sans données personnelles. Suivre la [recette Windows](validation-windows.md) pour les essais sur PC.
