# Veille et alertes · Sentinel 6.4 en préparation

Dans l’édition complète GitHub, ouvrez **Profils → Veille et alertes**. Chaque option s’applique immédiatement à ce compte. Vous pouvez replier le panneau sans arrêter la veille. **Réduire** laisse Sentinel ouvert. **Fermer** quitte l’application : aucune tâche planifiée, aucun service et aucun démarrage à la connexion.

## Être prévenu d’une nouvelle version

La recherche à l’ouverture reste active. En plus, Sentinel peut vérifier la dernière **stable** GitHub toutes les six heures pendant l’utilisation. Décochez la première option si vous préférez ne garder que le contrôle à l’ouverture et les recherches manuelles. Les contrôles périodiques attendent la fin des opérations et des confirmations en cours. Après un échec, ils réessaient au bout de 15, 30, 60, 120, 240 puis 360 minutes au maximum. Une lecture manquée ne prouve pas que le logiciel est à jour.

**Plus tard** masque l’encart pour cette version pendant 24 h, même après réouverture si Windows a enregistré le rappel. Une version différente peut être proposée. Pour installer plus tôt, ouvrez **Mises à jour**. Cette veille ne lance ni bilan ni recherche Windows Update ou WinGet. Le [catalogue des applications et pilotes](catalogue.md) conserve son propre rythme. Aucun Setup n’est téléchargé ni exécuté par une vérification.

## Surveiller les disques fixes

Cochez **M’avertir si un disque fixe manque d’espace**. Réglez le seuil sur **5, 10 ou 15 %** (10 % par défaut). Le relevé s’effectue à l’activation puis toutes les 15 minutes. **Mesurer** l’actualise immédiatement. Sentinel lit uniquement la capacité et l’espace disponible pour votre compte sur les lecteurs que Windows signale comme fixes, avec lettre. Les volumes réseau, optiques ou déclarés amovibles sont exclus. Un lecteur inaccessible n’est pas considéré comme plein.

Passé sous le seuil, un bandeau apparaît sur **Vue d’ensemble** et **Stockage**. Il indique le lecteur et l’espace libre. S’il y en a plusieurs, **Masquer** acquitte le premier et laisse voir le suivant. Avec le seuil de 10 %, il faut remonter à 12 % ou plus avant de pouvoir déclencher une nouvelle notification sous 10 %. Les acquittements sont propres à cette session et au seuil choisi. Aucune analyse de fichiers, suppression, libération cloud ou modification de disque n’est déclenchée.

## Garder Sentinel à portée de clic

Cochez **Afficher l’icône et les avis près de l’horloge**. Un clic restaure Sentinel ; le clic droit propose **Moniteur**, **Stockage**, **Mises à jour** et **Quitter Sentinel**. Les raccourcis ne valident aucune demande. En présence d’une décision en attente, ils ramènent la fenêtre au premier plan. Une installation ou un changement de fichier en cours garde les mêmes protections que la croix de fermeture.

L’icône et la surveillance des disques sont désactivées par défaut et indépendantes du [suivi sur sept jours](activite.md). Windows peut placer l’icône dans le menu des icônes masquées, différer ou supprimer les notifications. La fenêtre normale reste accessible par la barre des tâches.

## Confidentialité et limites

Seuls les choix de veille et le rappel (version et échéance) sont enregistrés pour ce compte (`HKCU\Software\SentinelMaintenance`, valeurs `WatchOptionsV1` et `ReleaseLaterV1`). Pas d’historique des relevés d’espace libre dans cette fonction. Une notification peut afficher la lettre d’un lecteur ou la version disponible sur le Bureau. Si l’enregistrement échoue, un avertissement apparaît dans **Profils**. La veille ne requiert pas de droits supplémentaires et ne modifie pas l’édition de diagnostic.

[Validation Windows](validation-windows.md) · [Données et services contactés](../PRIVACY.md) · [Suivi du lot](https://github.com/mathmart-AI/Sentinel/issues/29)
