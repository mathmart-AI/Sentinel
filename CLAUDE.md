# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Structure du projet

Ce dépôt contient deux versions du script de maintenance Windows :

- **Racine** — `Windows-Maintenance-v3.ps1` : version monolithique (1010 lignes), lancée via `Lancer-Maintenance.bat`
- **`latest/`** — v4 "Sentinel" : version active, modulaire, avec dashboard web

```
latest/
├── Windows-Maintenance-v4.ps1      ← Orchestrateur principal
├── Lancer-Maintenance-v4.bat       ← Lanceur interactif (admin auto)
├── fix_bom.py                      ← Script de correction encodage (CRITIQUE)
├── config.example.json
└── Modules/
    ├── Core.psm1                   ← State global, logging, lock, timeline, history
    ├── HealthChecks.psm1           ← DISM, SFC, SMART, batterie, EventLog
    ├── Security.psm1               ← Firewall, Defender, IOC, benchmark CIS, AutoFix
    ├── Performance.psm1            ← RAM, power plan, startup, services
    ├── Network.psm1                ← Diagnostic réseau, reset conditionnel
    ├── Cleanup.psm1                ← Temp, caches navigateurs, defrag/TRIM
    ├── Updates.psm1                ← Windows Update, winget, choco, scoop
    └── Reporting.psm1              ← Dashboard HTML, JSON, Prometheus (.prom)
└── web/
    ├── server.js                   ← Backend Node.js + WebSocket (port 3847)
    ├── package.json
    └── public/                     ← Frontend du dashboard
```

## Lancer le script (sur Windows)

```powershell
# Via le lanceur interactif (recommandé, auto-élévation admin) :
.\latest\Lancer-Maintenance-v4.bat

# Directement en PowerShell (doit être exécuté en admin) :
.\latest\Windows-Maintenance-v4.ps1 -Profile Full
.\latest\Windows-Maintenance-v4.ps1 -Profile Security -DryRun
.\latest\Windows-Maintenance-v4.ps1 -Profile Custom -SkipUpdates -SkipDefrag

# v3 (maintenu pour compatibilité) :
.\Windows-Maintenance-v3.ps1 -DryRun
```

## Lancer le dashboard web

```bash
cd latest/web
npm install
npm start        # Démarre sur http://localhost:3847
```

Le serveur communique avec PowerShell via WebSocket pour streamer les logs en temps réel.

## Règle critique : encodage UTF-8 BOM

**Tous les fichiers `.ps1` et `.psm1` DOIVENT être sauvegardés avec UTF-8 BOM.** Sans BOM, PowerShell 5.1 lit en ANSI, ce qui provoque :
- Des caractères corrompus sur les accents
- Des erreurs de syntaxe sur l'art ASCII de la bannière ("Accolade fermante manquante")

Après toute modification d'un fichier PowerShell, exécuter depuis `latest/` :

```bash
python fix_bom.py
```

`[Console]::OutputEncoding = [System.Text.Encoding]::UTF8` doit toujours se trouver **après** le bloc `param()` dans l'orchestrateur.

## Architecture v4 — points clés

- **Score santé global (0-100)** : moyenne pondérée de 4 sous-scores (Sécurité 35%, Fiabilité 25%, Stockage 20%, Performance 20%). Pénalités : Critical -25, High -15, Medium -7, Low -3.
- **Mode AutoFix** (`-AutoFix`) : déclenché depuis le dashboard, corrige automatiquement les failles (pare-feu, UAC, LLMNR, SMBv1). Implémenté dans `Security.psm1`.
- **Outputs générés** dans `C:\MaintenanceLogs\` : `.html` (dashboard), `.json`, `.prom` (Prometheus), `.log`, `history.json` (30 derniers runs).
- **Protection contre l'exécution concurrente** : lock file `.maintenance.lock` avec vérification du PID.
- **Timeout global** configurable (`-TimeoutMinutes`, défaut 60 min) avec saut direct vers la génération du rapport.

## Profils disponibles

| Profil | Description |
|---|---|
| `Full` | Tout activé |
| `Quick` | Sans MAJ ni defrag |
| `Security` | Audit seul (read-only) |
| `DryRun` | Simulation, aucune modification |
| `Custom` | Paramètres manuels |
