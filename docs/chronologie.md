# Chronologie locale · développement 6.3, bureau GitHub

Ouvrir **Historique → Chronologie locale**. L’affichage regroupe les rapports conservés, les mesures de stockage de la session et, sur demande uniquement, les métadonnées des journaux Windows. Aucune action sur le système ne part d’un événement.

- **24 h, 3 jours, 7 jours** : fenêtres glissantes d’heure réelle. Tri par instant, dates converties dans le fuseau local avec décalage explicite. Les entrées futures sont écartées. Les rapports correspondent à la fin de l’opération, pas forcément au moment d’une modification.
- **Lire les journaux Windows** : lecture locale, en arrière-plan, avec les droits du compte. Aucun effacement ni élévation. Les entrées ne sont pas actualisées automatiquement. Les canaux indisponibles et les plafonds atteints sont indiqués. Une absence d’événement ne garantit pas l’absence d’erreur.
- **Autour de l’incident** : pour une alerte Windows, revoir les 30 minutes avant et après, dans la période choisie. Ce bouton annule le filtre de thème et de niveau pour inclure, par exemple, une mise à jour réussie juste avant une erreur. Deux événements proches ne prouvent pas de causalité. Le canal, la source et le numéro sont à examiner ensemble.
- **Aperçu du ZIP** : tous les résultats du filtre, toutes pages confondues, réduits à des compteurs. Le fichier contient l’aperçu figé dans diagnostic.txt et rien d’autre. Dates UTC sans heures, catégories, niveaux, compteurs, version de Sentinel. Pas de noms, de chemins, d’identifiants d’événements ni de tailles de dossiers. Aucun envoi automatique.

## Portée

Les 30 derniers rapports locaux sont ceux de la liste d’origine. Les 30 dernières mesures de stockage de cette session sont conservées en mémoire sans chemin. Une taille antérieure s’affiche seulement si le module Stockage a pu comparer la même racine. Les analyses annulées sont ignorées ; les mesures partielles restent signalées.

La [lecture Windows](https://learn.microsoft.com/windows/win32/wes/consuming-events) est limitée à 256 éléments récents par canal dans les sept derniers jours. Système : critiques, erreurs et avertissements ; Application : critiques et erreurs ; Windows Update et Configuration Kernel-PnP : également les informations. Les erreurs d’affichage ou de configuration d’un périphérique peuvent ne pas être liées à une mise à jour de pilote. Un même incident peut apparaître dans plusieurs sources. Les compteurs distinguent des observations, pas des incidents uniques.

## Recette

Sans droits administrateur, choisir une période puis lire les journaux et changer de page pendant la lecture. Vérifier les filtres, une date avec changement d’heure et le retour depuis Détails. Comparer le créneau autour d’une alerte avec l’Observateur d’événements. Vérifier que l’aperçu et le seul fichier du ZIP coïncident et ne contiennent aucun texte brut des rapports ou des événements.
