# Températures et applications · développement 6.3, bureau GitHub

Ouvrir **Moniteur → Températures et applications**. Le direct ne crée pas de fichier. Il s'arrête hors de cette vue sauf si le suivi est activé. Les courbes globales à la seconde, les essais A/B et les captures de fluidité restent dans [le moniteur classique](moniteur.md).

## Laisser le PC travailler

1. **Direct** : attendre deux relevés pour le processeur, le GPU et les débits. Trier le top 5 ou le top 25 par CPU, GPU, RAM ou entrées/sorties. Un tiret signifie « non mesuré », pas zéro.
2. **Activer le suivi 7 j** autorise la conservation locale. On peut réduire Sentinel ou naviguer dans l’application. Relevés visés : environ 5 s dans cette vue, 30 s hors de cette vue, une minute pour les températures. Les relevés en retard ne sont pas rattrapés en rafale.
3. **1 h**, **24 h**, **7 jours** : vérifier le temps effectivement observé. Les agrégats sont classés en tranches UTC de 15 minutes (l’intervalle le plus ancien entamé est exclu). Un intervalle est affecté à la tranche où il se termine. Un écart supérieur à 90 s, une reprise sans référence ou un changement d’horloge ne produit pas de pic de débit. Les dates sont affichées en heure locale.
4. **Arrêter le suivi** conserve le bilan. Fermer Sentinel arrête aussi le suivi, sans service ni démarrage automatique : le réactiver à la prochaine ouverture si souhaité. **Effacer l’historique** après arrêt, puis confirmer, retire uniquement les tranches locales dédiées. Cette suppression n’est pas annulable. L’historique des opérations de maintenance est distinct.

## Lire les chiffres

Sur une période de suivi, **Autour du pic** filtre le classement sur le quart d’heure du maximum de la sonde choisie. Utilisez **Toute la période** pour revenir au bilan. Ce rapprochement ne prouve ni qu’une application tournait à la seconde du pic, ni qu’elle a causé la hausse. Un relevé thermique périmé disparaît du direct après deux minutes, le classement après 45 secondes. Les réponses trop tardives des fournisseurs sont ignorées.

- Seuls les processus accessibles du compte sont mesurés. Plusieurs exécutables de même nom sont regroupés (même s’ils sont dans des dossiers différents). Les programmes très courts, composants système et applications d’autres comptes peuvent manquer. Le temps vu n’indique pas le temps d’utilisation au premier plan.
- **CPU** : différence des [temps utilisateur et noyau](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes) par processus, divisée par la durée et le nombre de processeurs logiques actifs. Ne pas comparer à une fréquence ni à une consommation électrique.
- **GPU** : quand les compteurs PDH sont disponibles, additionner les processus homonymes sur un même moteur physique puis retenir [le moteur le plus sollicité](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/). Les moteurs qui travaillent en parallèle ne s’additionnent pas. Comme pour le CPU, le bilan rapporte la charge mesurée au temps total observé ; une application sans aucune mesure GPU reste sans valeur.
- **RAM** : somme des [mémoires résidentes](https://learn.microsoft.com/en-us/windows/win32/api/psapi/nf-psapi-getprocessmemoryinfo) instantanées ; les pages partagées peuvent compter plusieurs fois. CPU et RAM historiques sont pondérés par la durée sur la période couverte, y compris quand une application est absente. La colonne pic conserve le maximum échantillonné. Ce ne sont pas des maxima matériels continus.
- **E/S** : octets lus et écrits par les processus, réseau et périphériques compris, par seconde en direct et cumulés sur la période. Seuls les compteurs suivis sur deux relevés consécutifs donnent un delta.
- Température la plus chaude parmi les sondes reconnues de chaque famille, moyenne des relevés, pic daté et évolution des moyennes par quart d’heure. Les périodes vides restent vides. Impossible d’attribuer une température à une application ou de déduire une causalité.
- GPU : [compteur thermique WDDM](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_adapter_perfdata) si disponible, premier adaptateur physique de chaque carte DXGI non logicielle. Disques : compteurs de fiabilité Windows. CPU et complément GPU : WMI local si LibreHardwareMonitor ou OpenHardwareMonitor publie déjà des sondes compatibles. Ne lance ni programme tiers ni pilote. Aucune valeur inventée à partir d'une zone ACPI. HWiNFO n’est pas obligatoire.

## Données locales et limites

Seuls les relevés de suivi sont conservés dans `%LOCALAPPDATA%\SentinelMaintenance\Activite-v1` : noms de fichiers exécutables, durées, intervalles, consommation et températures. Pas de PID, commande, chemin, titre de fenêtre, numéro de série, export d’assistance ou envoi automatique. Ces noms peuvent révéler vos habitudes. Pas de chiffrement supplémentaire. Un fichier tournant par tranche, 672 au plus, au maximum 128 Kio par fichier, 256 noms par tranche et 2 048 pour un bilan. Les tranches expirées sont ignorées et purgées à la prochaine ouverture de ce volet ; aucune suppression en tâche de fond quand Sentinel est fermé. En cas d’arrêt brutal, la dernière minute peut manquer.

## Recette sur PC de test

- Vérifier les changements de tri et le regroupement des processus pendant une activité connue, puis réduire la fenêtre et contrôler la durée avant et après veille. Essayer aussi une navigation pendant un diagnostic.
- Observer avec et sans fournisseur de capteurs. Vérifier la lisibilité d’une sonde absente et comparer les températures disponibles au même instant. Comparer les définitions de compteurs avant d’interpréter un écart avec le Gestionnaire des tâches.
- Tester l'arrêt, la réouverture et l'effacement sur des données de test. Vérifier le temps CPU et la mémoire du moniteur en direct puis sur la durée, sur un PC portable et fixe. La simulation de huit jours des tests unitaires ne remplace pas un essai d’une semaine sur machine réelle.
