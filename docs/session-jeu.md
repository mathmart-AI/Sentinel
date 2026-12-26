# Un profil pour une partie

**Après la 6.1.0, en développement pour l’édition GitHub complète.** Aucune modification du diagnostic Microsoft Store. Ce mode est temporaire, mais les réglages de Windows s’appliquent à l’ensemble du compte, pas à un seul fichier .exe. Le jeu sert de repère pour restaurer les réglages, pas de cible à modifier.

## Démarrer

1. Lancez votre jeu normalement. Dans **Profils**, choisissez **Jeu**, **Jeu compétitif** ou **Jeu + capture**. Cliquez sur **Pour une seule partie**. Le bouton du mode permanent n’est plus disponible tant que vous ne quittez pas ce mode.
2. Cliquez sur **Lister les fenêtres ouvertes**. Vérifiez le nom du programme et son PID dans le Gestionnaire des tâches, puis sélectionnez le jeu, pas son lanceur. La liste ne garantit pas qu’un programme est un jeu. Une fenêtre cachée, protégée ou ouverte depuis un autre compte peut être absente. Ne modifiez pas les protections pour la faire apparaître.
3. Relisez le détail, cliquez sur **Préparer cette session**, puis confirmez ou annulez. Aucun profil n’est appliqué automatiquement lorsque vous lancez un jeu. Si une sauvegarde existe déjà, restaurez d’abord vos anciens réglages ou conservez votre profil actuel.
4. Vous pouvez naviguer, utiliser le [moniteur](moniteur.md) et réduire Sentinel. Les autres opérations de maintenance sont indisponibles jusqu’à la fin de la session.

## Effet et limites

Seuls les changements annoncés sont demandés. **Jeu** active le mode Jeu et coupe la capture Xbox et Game DVR. **Jeu + capture** active le mode Jeu et conserve les options de capture précédentes. **Jeu compétitif** coupe aussi l’enregistrement en arrière-plan, les effets de transparence et les animations de la barre des tâches. Le plan d’alimentation et les protections du PC ne sont jamais modifiés par la session. Certains réglages sont relus uniquement au lancement d’un jeu ou à l’ouverture de session Windows : la prise d’effet immédiate et un gain en FPS ne sont pas garantis.

## Terminer et récupérer

Fermez le jeu ou utilisez **Terminer et restaurer** pour conserver le jeu ouvert. Fermer Sentinel demande aussi la restauration : attendez la vérification. La fin de la fenêtre visuelle n’est pas toujours celle du processus. Si un lanceur reste en arrière-plan, arrêtez la session manuellement. Un jeu relancé est une nouvelle instance, qui n’est pas suivie automatiquement.

Si Windows s’arrête brutalement, rouvrez Sentinel avec le même compte, puis **Vérifier dans Profils → Restaurer → Restaurer les réglages**. Relisez et confirmez. Sentinel ne réapplique rien au démarrage. Il récupère les valeurs absentes ou présentes avant la session, uniquement lorsque leurs valeurs actuelles correspondent encore à celles appliquées. Il ne force pas la restauration d’un réglage changé entre-temps. Si une lecture échoue, actualisez la page. Ne supprimez pas la sauvegarde et ne rétrogradez pas Sentinel en cours de session.

## Données locales

Le choix utilise les fenêtres visibles, le nom de l’exécutable, son identifiant et son instant de création, en mémoire, pour distinguer deux instances. Ni titre de fenêtre, ni ligne de commande. Sentinel ne lance, ne ferme et ne modifie aucun programme. La sauvegarde du compte dans `HKCU\Software\SentinelMaintenance` conserve les réglages, un identifiant local de la machine et la mention de session temporaire. Ni le nom du jeu ni le PID n’y sont inscrits. L’historique de l’action indique le résultat, pas le jeu choisi.

Références : [énumération des fenêtres](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-enumwindows), [date de création](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes), [attente de terminaison](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject).
