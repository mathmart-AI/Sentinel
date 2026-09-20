# Organisation de Sentinel v4.2

## Points d’entrée

- `Windows-Maintenance-v4.ps1` orchestre les modules PowerShell.
- `Lancer-Maintenance-v4.bat` prépare et lance le dashboard local.
- `Modules/` contient les diagnostics et les opérations de maintenance, dont Gaming.
- `tests/` contient les validations PowerShell.
- `docs/` contient ce guide et la [recette Windows](VALIDATION.md).

La racine contient une seule version active. Les anciennes versions, archives et dépendances installées ne font pas partie des sources publiées.

## Dashboard

```text
web/
├── server.js                    HTTP, authentification, WebSocket et cycle des runs
├── lib/
│   ├── profiles.js              Catalogue des profils exposés dans l’interface
│   ├── maintenance-options.js   Validation et arguments PowerShell
│   └── text-stream.js           Décodage UTF-8 et bornage des lignes
├── public/
│   ├── index.html
│   ├── style.css
│   ├── app.js                   État du dashboard, événements et résultats
│   └── console-view.js          Affichage du journal par lots
├── scripts/check.js             Vérification de tous les fichiers JavaScript
└── test/                        Tests unitaires et intégration HTTP/WebSocket
```

Le catalogue fournit également la liste des profils autorisés côté serveur. Pour ajouter un profil, il faut encore implémenter son comportement dans PowerShell et adapter le frontend lorsque nécessaire.

## Optimisations appliquées

- Le journal ajoute les lignes dans un `DocumentFragment` une fois par frame. Il conserve au maximum 500 lignes affichées et 500 lignes en attente, y compris quand l’onglet est masqué. Le défilement automatique respecte la lecture des anciennes lignes.
- La remise à zéro des données et de l’interface passe par une seule fonction, y compris lorsqu’une exécution est démarrée par une autre fenêtre.
- Les sorties PowerShell sont décodées progressivement avec `StringDecoder`. La limite de 256 K caractères est appliquée aux lignes complètes comme aux lignes fragmentées ; une ligne tronquée n’est émise qu’une fois.
- Les runs terminés expirent après dix minutes, avec purge toutes les minutes, même sans nouvelle exécution. Au maximum trois runs terminés sont conservés.
- Le snapshot CPU/RAM utilise une seule énumération des processus. Les informations CPU du serveur utilisent une seule interrogation par requête.
- `fix_bom.py` parcourt les sources une seule fois, ignore les dépendances avant de les parcourir et ne relit pas chaque fichier pour comparer son contenu. Il poursuit les autres fichiers en cas d’erreur et retourne un code non nul.

## Limites et pistes suivantes

- Le timeout global PowerShell est vérifié entre les étapes : interrompre une commande native longue nécessiterait une gestion explicite de son processus et de ses sorties.
- La reprise WebSocket conserve les 1 500 derniers événements. Un snapshot de l’état permettrait de reconstruire toutes les anciennes étapes après une longue déconnexion.
- La lecture du rapport final JSON reste synchrone, avec une taille maximale de 20 Mo. Un passage à l’asynchrone doit préserver l’ordre entre rapport et fin du processus.

Ces pistes demandent des tests supplémentaires du cycle d’exécution. Aucun gain global de durée de maintenance n’est revendiqué sans mesure sur une machine de test.
