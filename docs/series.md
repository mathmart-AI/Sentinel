# Benchmark · séries de mesures et CSV

**6.6.0-preview.1 · Édition complète GitHub · non publiée.** Ces commandes ne sont pas présentes dans l’édition de diagnostic du Store. Commencez par [mesurer A puis B](benchmark.md) sur secteur, après avoir enregistré votre travail. Changer d’onglet ne démarre ni WinSAT ni un profil.

## Comparer plusieurs essais

1. Répétez les essais manuellement, sans modifier les réglages entre deux essais d’un même groupe. Laissez le PC au repos entre deux tests.
2. Dans **Benchmark → Séries et CSV**, cochez les mesures utiles. Les plus récentes sont en haut de la liste.
3. Cliquez sur **Comparer**. Le premier groupe est celui de la plus ancienne mesure cochée. **Modifier le choix** conserve les coches. **Tout décocher** ne supprime aucune mesure.
4. Lisez, par composant, la médiane et l’intervalle du minimum au maximum. Par exemple, 7,4 et 7,5 donnent 7,45. Avec 7,8, 7,9 et 9,5, la médiane est 7,9 et l’intervalle 7,8–9,5. La différence des médianes vaut +0,45 point. Une valeur atypique reste visible dans l’intervalle. Un écart ou des intervalles distincts ne prouvent pas un gain ni une différence de FPS.

Il faut au moins deux mesures par profil. Les essais d’un groupe doivent correspondre aux mêmes réglages contrôlés et au même plan. Un profil non identifié n’est pas renommé en « Équilibré » : seules les empreintes identiques permettent de regrouper ces essais. Les conditions de [comparaison A/B](benchmark.md) sont contrôlées pour chaque paire, y compris entre les séries. Une incompatibilité ou une donnée absente ne masque que les résultats concernés. Les anciens essais 6.5 sans empreinte restent lisibles et exportables, mais ne justifient pas une médiane.

## Après restauration

Après A, appliquez volontairement un profil permanent, mesurez B puis utilisez **Profils** pour restaurer la sauvegarde après vérification. Sentinel relit les réglages. Une restauration réussie n’est pas nécessairement un retour à A : la sauvegarde peut être plus ancienne. Un échec, une restauration partielle, des informations manquantes ou des réglages différents ne déclenchent pas C.

Si B est le dernier essai et que le changement puis le retour à A sont vérifiés, **Mesurer C** permet un nouvel essai sur confirmation. **Ignorer C** conserve A et B. Si la mesure échoue ou si les réglages ont changé, A et B restent enregistrées. C est comparé à A, pas au score de santé. Une nouvelle sélection de A ou B remplace la relation A/B/C sans effacer les essais ; les 30 mesures les plus récentes sont conservées en protégeant A.

Avant de solliciter le PC, Sentinel relit le journal du compte. Si ce journal a changé ou ne peut plus être lu, l’essai ne démarre pas : rouvrez Sentinel. Pour C, Sentinel vérifie aussi que les réglages correspondent encore à A et que la restauration est terminée. Si ce n’est plus le cas, vérifiez **Profils** ou choisissez **Ignorer C**. Les conditions sont contrôlées à nouveau à la fin du test. Le journal n’est jamais transmis à l’assistant administrateur.

## Export et confidentialité

**Aperçu CSV** montre le contenu avant écriture. **Annuler** ou quitter la page ferme l’aperçu. **Enregistrer le CSV** crée un fichier unique dans le dossier des rapports de ce compte. Aucune pièce jointe ni envoi réseau. Un fichier existant n’est jamais remplacé. Pour un tableur, choisir UTF-8, séparateur point-virgule et virgule décimale. Les cellules de texte sont citées, les guillemets doublés et les amorces de formule neutralisées. Le fichier contient les dates locales, les catégories de profil et d’alimentation et les scores bruts choisis. Les valeurs absentes restent vides.

Dans `%LOCALAPPDATA%\SentinelMaintenance`, le premier enregistrement crée `benchmark-v2.json` à partir de `benchmark-v1.json` s’il existe, sans écrire dans v1. Les deux versions ne se synchronisent pas. Si v2 est endommagé, la lecture s’arrête au lieu de présenter une ancienne copie comme actuelle. Pour effacer les données du benchmark Sentinel, fermez l’application, retirez **les deux journaux** et les CSV exportés. Retirer v2 seul rendrait v1 à nouveau visible. Les rapports WinSAT de Windows et sauvegardes de profil restent distincts. Voir [Confidentialité](../PRIVACY.md).

## Sur un PC de test

- Ouvrir une copie du journal 6.5 sur Windows 10 puis 11 x64. Contrôler les dates et A/B, enregistrer une nouvelle mesure, redémarrer et vérifier le fichier d’origine inchangé.
- Comparer deux essais puis trois, vérifier l’effet d’une valeur atypique et celui d’une donnée manquante. Vérifier le rendu clair/sombre à 880 × 580 et 1 150 × 775 et aux mises à l’échelle utilisées.
- Sur un poste dédié, confirmer séparément le profil, B, la restauration et C. Contrôler l’absence de mesure automatique, le retour après redémarrage et **Ignorer C**. Les échecs partiels sont simulés dans les tests sans endommager de sauvegarde.
- Annuler un aperçu, vérifier l’absence de fichier, puis exporter deux mesures. Ouvrir le CSV hors ligne et comparer les huit colonnes à l’aperçu. Ne pas joindre les journaux privés à un ticket.

## Rejouer les rendus sans lancer WinSAT

Sur la même machine, définir `SENTINEL_UI_TEST_DIR` sur un dossier de test vide. Exécuter deux fois `cargo test --locked -- --exact benchmark::tests::benchmark_renders_and_exposes_only_explicit_choices benchmark::tests::collections::series_controls_are_visible_and_selection_does_not_jump` sans changer de dossier de rendu. Le premier passage produit 32 images, le second compare leurs pixels. Les données et l’heure du nom de fichier sont fixes dans ces vues de démonstration uniquement.
