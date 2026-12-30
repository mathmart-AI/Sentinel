# Sentinel 7.0 · première préversion de l’interface

[Ticket #35](https://github.com/mathmart-AI/Sentinel/issues/35) · [Spécification visuelle](verre-fume.md) · [Mesures de référence #40](https://github.com/mathmart-AI/Sentinel/issues/40)

Cette branche de travail part de la 6.5.0. Elle ne constitue ni une version stable, ni une mise à jour du produit Microsoft. Les séries de benchmark de la [branche 6.6](https://github.com/mathmart-AI/Sentinel/pull/43) ont leur propre calendrier. Réintégrer les versions intermédiaires avant d’établir la candidate finale.

## Essai de l’interface

- Dans la barre latérale, choisir **Thème → Verre fumé**. Revenir à **Système**, **Clair** ou **Sombre** ne change pas de page et ne relance aucune mesure. Le mode Système reste le choix par défaut.
- Depuis **Vue d’ensemble → Personnaliser**, choisir **Simple** ou **Détaillé**, masquer un bloc, désactiver les astuces ou réinitialiser l’accueil. Ces choix sont limités à la session. Les alertes importantes, les échecs de sauvegarde et les demandes de confirmation ne sont pas des astuces.
- Sans bilan complet il n’y a pas de note inventée. La jauge de santé ne représente ni un test WinSAT ni une vitesse. Ouvrir le **Moniteur**, attendre quelques échantillons et revenir à l’accueil. Le graphique reprend la dernière capture en mémoire, avec heure, valeur, unité et pic. Ce n’est pas un flux en direct : la navigation ne démarre aucun journal.
- Les flèches gauche et droite parcourent processeur, mémoire, GPU et lecture disque. Avec **Maj**, elles changent la période (1, 5 ou 15 minutes). Pour les machines à plusieurs GPU ou disques, consulter le Moniteur pour le détail : l’accueil présente le premier compteur correspondant, avec son nom, pas une somme.
- Le bloc **Espace disque** indique le volume consulté ayant la plus petite proportion d’espace libre. L’édition complète affiche aussi le dernier indice WinSAT conservé. L’édition diagnostic affiche à sa place le nombre d’applications du dernier inventaire, sans lancer de recherche.
- **F7** ouvre ou ferme la personnalisation depuis l’accueil. **Tab** et **Maj+Tab** passent d’un réglage visible au suivant ou au précédent. **Entrée** applique le choix, **Échap** ferme le panneau. Les flèches de la courbe sont suspendues dans ce panneau.
- **F6** place le focus dans la barre latérale ; **Tab** et **Maj+Tab** parcourent les pages disponibles, **Entrée** ouvre la sélection, **Échap** quitte la sélection ou ferme la personnalisation. Les touches déjà traitées par un champ ne sont pas réinterprétées. Ces raccourcis ne valident pas une opération.

## Compatibilité et accessibilité

La clé locale `AppearanceV1` conserve les codes 0 (Système), 1 (Clair) et 2 (Sombre). Le code 3 signifie Verre fumé. Valeur inconnue : Système. Écriture impossible : préférence de session uniquement, avec indication visible. Le diagnostic utilise exclusivement les paramètres locaux du paquet ; il ne partage pas le registre de l’édition complète.

Les préférences de contraste et d’effets Windows sont relues à l’ouverture, au retour du focus et après un changement de profil. Elles ne sont jamais modifiées pour afficher le thème. Le verre est simulé par des surfaces Iced, sans prise de vue du bureau. Le contraste élevé priorise les couleurs du système ; un refus de transparence remplace le verre par du graphite opaque. La transition de navigation s’arrête après 280 ms maximum de temps d’animation, et n’est pas amorcée si ces effets ou le mouvement sont désactivés. La présence du Moniteur ou d’une opération active peut en revanche nécessiter ses propres rafraîchissements.

### Contrôles avant de retenir une candidate

1. Compiler et tester en mode normal puis avec `--features store`. Les tests `workspace::tests`, `ui::palette::tests` et `store::tests` couvrent navigation, confirmation, interruption des effets, contrastes et séparation des éditions. `SENTINEL_UI_TEST_DIR` dans un dossier vide et le filtre `glass_previews` permettent de recréer quinze vues synthétiques par édition (880 × 580, 1 150 × 775 et 1 440 × 900). Le test `accessible_dashboard_across_breakpoints` vérifie aussi quatre dispositions sur douze tailles de fenêtre dans trois modes (opaque, animations réduites, contraste élevé). Pour neuf rendus supplémentaires par édition, utiliser `SENTINEL_UX_CHECK` dans un dossier vide. En contraste élevé, vérifier que les jauges distinguent le fond du remplissage (par exemple 58 % occupés) et que la courbe reste visible sans grille de même couleur.
2. Sur des PC Windows 10 et 11 x64 : compte standard, contraste élevé, transparence et animations coupées, écrans à 100/125/150/200 %, déplacement entre écrans. Vérifier les menus, les courbes sans compteur et les champs au clavier, puis réduction, restauration, changement de thème en cours de bilan et annulation d’une confirmation. Aucun changement réel de maintenance n’est nécessaire.
3. Sur la VM éphémère de validation complète, le parcours depuis la 6.5 prépare la préférence Sombre avant la mise à niveau. Le test vérifie sa relecture, enregistre Verre fumé et vérifie la conservation de la valeur après une nouvelle ouverture. Il ne touche ni aux réglages d’affichage Windows ni aux données du MSIX. Sur PC, reprendre les anciennes préférences, y compris le cas d’une écriture refusée. Vérifier que seule la préférence de thème survit à une relance de l’édition diagnostic. Tester en environnement isolé le retour depuis la version du Store réellement diffusée, avec la même identité.
4. Sur le même PC et avec le même scénario, comparer l’interface précédente, Sombre puis Verre fumé. Documenter version Windows, processeur, mémoire, GPU et échelle. Sur cinq minutes par scénario (repos, fenêtre réduite, Moniteur), relever démarrage, mémoire, CPU et réactivité ; noter les écarts et les régressions. Ne pas substituer des mesures de VM aux essais #40.

## Dossier Microsoft à conserver en brouillon

**Aucun envoi sur cette branche.** Le suffixe `-preview.1` interdit la génération du paquet de distribution. Le seul livrable de la CI du diagnostic sur la PR est `Sentinel-Diagnostic-Apercus`, quatre captures PNG fictives comparées pixel par pixel à un second rendu et conservées sept jours. La CI de diagnostic vérifie le binaire Windows, l’identité et les captures, sans accès à Partner Center. Sur une VM éphémère, elle ouvre deux fois le diagnostic non empaqueté, vérifie réduction, restauration et arrêt normal et relève CPU et mémoire pendant dix secondes par état. Ce contrôle ne mesure pas les performances du thème Verre fumé sur un PC physique et ne teste pas l’installation MSIX.

Voir aussi le [brouillon de fiche, de notice en deux langues et de recette de mise à niveau](diagnostic-7.md). À terme, pour une stable 7.0.0, vérifier que `7.0.0.0` est disponible pour l’[identité existante](microsoft-store.md#produit-et-propriétés). Revalider la [recette](microsoft-store.md#construction-et-recette-avant-envoi) et le manifeste, les empreintes, la provenance et l’installation isolée avant de préparer le fichier `Sentinel-Store-7.0.0-x64.msixupload`. Le Setup et le ZIP GitHub ne sont pas les fichiers de soumission.

**Description courte proposée** : Faites le bilan du PC et retrouvez vos mesures dans un tableau de bord personnalisable.

**Nouveautés proposées** : Découvrez le thème Verre fumé, adaptez la vue d’ensemble et parcourez la navigation au clavier. Consultez les dernières mesures du Moniteur, l’espace disque et le nombre d’applications recensées. Cette édition de diagnostic ne modifie pas Windows.

**Visuels à régénérer depuis la candidate** : accueil système, accueil Verre fumé, applications de démonstration et stockage fictif. Utiliser uniquement les captures du profil diagnostic. Aucun logo, compte, chemin privé ou résultat du poste de développement à ajouter.

**Justification de runFullTrust à actualiser avant envoi** :

> Sentinel-Maintenance is a native Rust Win32 desktop diagnostic app. It runs at medium integrity as the signed-in user. It uses desktop APIs to query Windows hardware, Plug and Play, event logs, startup entries, installed applications, security status, performance counters and available disk health data. On user request it inspects local storage, compares candidate duplicate contents, estimates cache sizes from metadata and reads a user-selected frame-time CSV. Results stay in memory for the session. Only the theme is saved in package-local settings. The Store build does not request elevation, run WinSAT, install updates or drivers, change startup entries, run repairs or delete files. Application updates are managed by Microsoft Store.

**Notes pour les tests** :

> No sign-in is required. In the French UI, select “Lancer le bilan”. Use “Thème” to choose “Verre fumé”, open “Moniteur”, wait for samples, then return to “Vue d’ensemble”. Use “Personnaliser”, switch between “Simple” and “Détaillé”, and reset. Use F6, Tab, Enter and Escape for the sidebar. On the overview page, press F7 to customize the dashboard, Tab or Shift+Tab to move, Enter to apply and Escape to close. Inspect “Applications” or select a small local test folder under “Stockage”. Missing counters and denied access may be reported as unavailable. Reopen: the theme is retained, diagnostic results are not. Links to privacy and help open GitHub only when clicked.

**À réconcilier avec la politique FR/EN et les pages publiques avant envoi** : mesures et essais en mémoire, métadonnées des caches et CSV sélectionné, absence de collecte automatique du benchmark et de transmission des résultats par le diagnostic. Relire la description, les données déclarées et les permissions sur la version effectivement destinée au Store. La documentation de la 6.0.1 décrit la première version, pas ces changements.
