# Consignes de développement — Sentinel

## Organisation

L’application Windows active, Sentinel 5, est en Rust à la racine : `src/` contient les modèles, la logique testable et l’interface iced, `src/windows/` les API et opérations natives. Les tests de lecture des fournisseurs Windows sont séparés des tests unitaires. Ne pas lancer de maintenance réelle sur le poste de développement. Voir `README.md`, `installer/package.py` et `docs/validation-windows.md`.

Valider avec `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings` et `cargo test --locked`. Depuis un autre OS, compiler aussi pour Windows x64. Ne pas versionner `target/` ou `dist/`.

La version PowerShell v4.2 reste disponible à la racine (voir `docs/SENTINEL-v4.md`) :

- `Windows-Maintenance-v4.ps1` : orchestrateur PowerShell.
- `Lancer-Maintenance-v4.bat` : lanceur du dashboard avec élévation administrateur.
- `Modules/` : Core, HealthChecks, Security, Performance, Gaming, Network, Cleanup, Updates et Reporting.
- `web/server.js` : serveur local authentifié et gestion des exécutions.
- `web/lib/` : profils, validation des options et décodage des sorties.
- `web/public/` : interface du dashboard.
- `tests/` et `web/test/` : validations PowerShell et JavaScript.
- `config.example.json` : configuration de référence.
- `docs/ARCHITECTURE.md` et `docs/VALIDATION.md` : architecture et recette Windows.

## Encodage PowerShell

Tous les fichiers `.ps1` et `.psm1` doivent rester en **UTF-8 BOM avec CRLF** pour Windows PowerShell 5.1. Après toute modification PowerShell, exécuter depuis la racine :

```powershell
python .\fix_bom.py
```

Dans l'orchestrateur, `[Console]::OutputEncoding` doit rester après le bloc `param()`.

## Validation

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\Invoke-StaticValidation.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\Invoke-CoreSelfTest.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\Invoke-CleanupSelfTest.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File .\tests\Invoke-GamingSelfTest.ps1

cd .\web
npm ci
npm run check
npm test
npm run audit
```

Les tests n'exécutent pas de maintenance Windows réelle. Les essais Full, AutoFix et Gaming Enable sont décrits séparément dans la recette Windows.

## Comportements à préserver

- Scores pondérés : Sécurité 35 %, Fiabilité 25 %, Stockage 20 %, Performance 20 %. Pénalités par finding : Critical −25, High −15, Medium −7, Low −3.
- Profils Full, Quick, Security, Gaming et Custom ; le profil web DryRun correspond à `Full -DryRun`.
- Security audite par défaut ; les remédiations exigent `-AutoFix` et une sauvegarde préalable.
- Gaming audite par défaut ; Enable et Restore doivent préserver les protections de sécurité et la réversibilité des réglages.
- DryRun conserve les écritures de logs, verrou et rapports, mais n'applique pas de maintenance.
- Le verrou d'exécution concurrente vérifie le PID. Le timeout global est contrôlé entre les étapes.
- Les rapports vont par défaut dans `C:\MaintenanceLogs\` ; ne pas versionner les rapports, les configurations personnelles, les dépendances installées ou le binaire Node.js téléchargé.
- Le dashboard écoute sur `127.0.0.1:3847`, exige un jeton et contrôle l'origine des requêtes.
