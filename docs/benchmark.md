# Benchmark WinSAT · édition GitHub 6.5.0

[Suivi #33](https://github.com/mathmart-AI/Sentinel/issues/33). La version 6.4 et l’édition de diagnostic du Microsoft Store ne proposent pas cet onglet. Le benchmark ne change ni les réglages du PC ni l’indice de santé de Sentinel.

> **6.6 en préparation.** Pour les comparaisons de séries, le contrôle après restauration (C), la reprise du journal et les exports CSV locaux, voir le [guide de la préversion](series.md).

## Mesurer avant et après

1. Branchez le PC sur secteur, utilisez une session locale, enregistrez vos documents et fermez les applications lourdes. Terminez les mises à jour en attente de redémarrage et toute capture A/B du Moniteur.
2. **Benchmark → Consulter le dernier bilan** affiche le résultat formel que Windows possède déjà. Cette lecture ne lance pas de test et ne compte pas comme un nouvel essai.
3. Pour un nouvel essai, activez les droits si nécessaire, puis choisissez **Mesurer A**. L’autorisation Windows ne remplace pas la confirmation de charge. Le test peut durer plusieurs minutes. Gardez la machine au repos. Vous pouvez réduire Sentinel et consulter les autres pages.
4. Une mesure valide devient la référence **A**. Le bouton **Profils** ouvre la page sans appliquer de profil. Ne changez qu’une chose à la fois. Après un changement permanent effectué et vérifié dans Sentinel, le détail des réglages est rattaché à l’historique. Si vous devez redémarrer, la référence reste enregistrée.
5. Dans les mêmes conditions, choisissez **Mesurer B** et confirmez. Les nouveaux essais valides remplacent la sélection B sans changer la référence A. Pour comparer deux autres essais, utilisez **Choisir A**, puis **Choisir B** sur une mesure plus récente.
6. **Retirer** demande confirmation et n’efface jamais un rapport de Windows. En retirant A, on dissocie la paire sans supprimer B. Jusqu’à 30 mesures sont conservées : une fois cette limite atteinte, l’essai le plus ancien autre que A est remplacé.

## Interpréter les mesures

L’indice et les quatre sous-scores (processeur, mémoire, disque principal et graphisme du bureau) proviennent de Windows. Les écarts sont exprimés en **points WinSAT** : passer de 7,4 à 7,7 donne **+0,3 point**. Ce n’est ni un pourcentage d’accélération ni une preuve que la modification est à l’origine de l’écart. Le score graphique 3D historique est exclu ; pour les FPS et la régularité en jeu, voir [Temps d’image](temps-image.md).

| Condition différente ou inconnue | Conséquence |
| --- | --- |
| Build Windows (révision comprise), plan d’alimentation inconnu, charge CPU initiale non disponible | Tous les écarts sont masqués. |
| Charge CPU initiale supérieure à 25 % ou différence de plus de 15 points entre essais | Tous les écarts sont masqués. Seuils prudents propres à Sentinel, pas des critères Microsoft. |
| Processeur ou configuration mémoire | Indice, CPU et mémoire masqués. |
| Disque principal ou empreinte du disque | Indice et disque masqués. |
| Adaptateurs graphiques ou versions de pilotes | Indice et graphisme masqués. |
| Deux plans d’alimentation connus mais différents | Changement signalé : le plan peut justement être la variable que le profil modifie. |

Les valeurs restent visibles quand un écart est masqué. Un tiret indique une donnée absente. Le profil est identifié à partir des réglages appliqués et relus ; sans historique antérieur, une sauvegarde permanente cohérente et un profil compatible unique sont nécessaires. Un nom de plan d’alimentation ne suffit pas. La liste des changements concerne les profils appliqués par Sentinel, pas les manipulations faites dans d’autres outils.

## Limites et données locales

- Le [service d’évaluation Windows](https://learn.microsoft.com/en-us/windows/win32/winsat/using-winsat) peut être absent ou indisponible. Aucune installation de composant, tâche planifiée, évaluation au démarrage, relance automatique ou commande libre. L’édition complète appelle l’[évaluation formelle](https://learn.microsoft.com/en-us/windows/win32/api/winsatcominterfacei/nf-winsatcominterfacei-iinitiatewinsatassessment-initiateformalassessment) au moyen de l’API COM intégrée, équivalent du test complet `winsat formal`.
- Sentinel vérifie le [code de fin](https://learn.microsoft.com/en-us/windows/win32/api/winsatcominterfacei/nf-winsatcominterfacei-iwinsatinitiateevents-winsatcomplete), l’état du matériel, les scores et la date dans le [bilan XML formel](https://learn.microsoft.com/en-us/windows/win32/api/winsatcominterfacei/nf-winsatcominterfacei-iqueryrecentwinsatassessment-get_xml). Un résultat antérieur, incomplet, daté en dehors de l’essai, associé à un changement d’horloge ou à un changement de configuration est écarté. Un passage sur batterie ou un délai de 20 minutes entraîne une demande d’arrêt et le rejet du résultat. Aucune interruption forcée de processus.
- Le journal du compte `%LOCALAPPDATA%\SentinelMaintenance\benchmark-v1.json` et les [données de comparaison](../PRIVACY.md) restent sur le PC. Si ce fichier est illisible, ne le publiez pas : fermez Sentinel, conservez-en une copie privée et déplacez-le avant de relancer l’application. Un effacement du journal ne restaure pas un profil. Voir [Restauration](restauration.md).

## Recette sur PC dédié

À effectuer manuellement sur **Windows 10 et Windows 11 x64** compatibles, hors ligne également, après accord pour le test de charge. Ne pas utiliser un poste de développement ou la CI pour lancer WinSAT.

- Ouvrir l’onglet sur un compte standard sans rapport antérieur. Consulter, refuser l’élévation puis annuler à la confirmation : aucun essai créé. Si un bilan existe, noter sa date et vérifier qu’une simple lecture laisse A et B intacts.
- Vérifier le refus sur batterie et en Bureau à distance. Sur secteur, confirmer A, réduire puis restaurer la fenêtre, naviguer et vérifier le refus d’un second essai concurrent. Contrôler la date réelle, les scores et la charge observée.
- Appliquer après aperçu un profil permanent réversible. Fermer puis rouvrir Sentinel, y compris après un redémarrage. Retrouver A et le changement vérifié. Confirmer B et vérifier chaque écart ou son motif d’absence. Restaurer les réglages d’origine avec accord.
- Choisir d’autres paires, annuler puis confirmer un retrait. Vérifier la persistance après réouverture, la préservation du bilan Windows et l’absence de données du benchmark dans les exports de diagnostic.
- Dans l’édition Store : aucun onglet Benchmark, aucune commande de mesure. Les tests simulés et la compilation x64 ne remplacent pas cette recette.
