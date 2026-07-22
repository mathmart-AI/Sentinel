# Bilan du projet : Sentinel Windows Maintenance v4.2

> Mise à jour juillet 2026 — le bilan v4.0 historique est conservé plus bas, mais la version active se trouve dans `latest/` et porte désormais le numéro 4.2.

## État actuel v4.2

- Configuration JSON réellement appliquée, profils distincts et scores ventilés par catégorie.
- DryRun non mutateur pour la maintenance, avec DISM CheckHealth et SFC verifyonly.
- AutoFix protégé par une sauvegarde préalable, un point de restauration optionnel et une revérification des corrections.
- Profil Gaming dédié avec audit, optimisation ciblée, sauvegarde atomique, rollback immédiat et restauration strictement validée.
- Les protections Defender, pare-feu, VBS/Memory Integrity, HAGS et les services Xbox restent hors du périmètre des optimisations Gaming.
- Contrôles renforcés : tâches planifiées, signatures Authenticode, permissions des partages SMB, exposition RDP et mini-baseline CIS-like.
- Nettoyage borné aux chemins sûrs, sans suivi des jonctions/liens symboliques, avec comptage explicite des échecs de suppression.
- Dashboard local authentifié, corrélation Run ID, reprise après reconnexion et absence de faux score en cas d’échec.
- Lanceur migré vers Node.js 24 LTS avec validation Authenticode et empreinte SHA-256 officielle épinglée.
- Validations statiques et tests autonomes du cœur, du nettoyage et du profil Gaming disponibles dans `latest/tests/`.

---

## Historique du bilan v4.0

Voici un résumé complet de tout le travail effectué au cours de notre session pour réparer, stabiliser et améliorer le dashboard de maintenance Windows Sentinel.

---

## 🛠️ 1. Correction des crashs critiques PowerShell (Exit Code 1)
- **Le problème :** L'interface Node.js se lançait mais le script PowerShell s'arrêtait immédiatement en arrière-plan avec une erreur sans remonter de logs dans le dashboard.
- **La solution :** 
  - Découverte et correction d'une erreur de syntaxe sur l'interpolation de variable (`$Name:` corrigé en `${Name}:`) à l'intérieur du module `Network.psm1`.
  - Ajout de mécanismes de défense (`defensive programming`) dans le constructeur de l'état système (`$script:NetDiag`) pour empêcher le script principal `Windows-Maintenance-v4.ps1` de s'effondrer si certaines analyses réseau étaient passées.

## 🔣 2. Standardisation de l'encodage et Parser Error
- **Le problème :** Les accents (ex. "Libéré") remontaient en caractères effacés dans le Web ou sous forme de point d'interrogation (`?`). De plus, le script retournait par moment l'erreur : `Accolade fermante manquante`.
- **La solution :**
  - PowerShell a besoin de la balise invisible **UTF-8 BOM** en début de fichier pour bien lire les chaînes de caractères complexes ou le code ASCII-Art (les cadres de la bannière). Lorsqu'elle manquait, PowerShell lisait en ANSI et "avalait" des vrais guillemets en tentant de lire de l'art ASCII.
  - Déplacement de la commande `[Console]::OutputEncoding = UTF8` obligatoirement après le bloc `param()`.
  - Utilisation systématique du script Python `fix_bom.py` pour forcer la présence du BOM sur tous les fichiers source `.ps1` et `.psm1`.

## 🎨 3. Ajustements Esthétiques du Dashboard Web
- **Le problème :** La jauge radiale du Score Global (ex: *61 - A Surveiller*) affichait un carré visuel coupant l'effet de brillance ("Glow filter drop-shadow") au niveau des limites du calque.
- **La solution :** Injection de la règle CSS `overflow: visible;` sur l'encapsuleur SVG dans `style.css` pour autoriser le rayonnement lumineux au-delà de sa zone initiale.

---

## 🚀 4. La dernière modification : Le Mode Remédiation (Auto-Fix)
**C'est la toute dernière fonctionnalité majeure que nous avons codée d'un bout à l'autre.**
Le but initial etait de ne plus se contenter d'avertir l'utilisateur d'une faille, mais de lui donner le pouvoir de la réparer :

1. **Dashboard UI (`index.html` / `app.js`)** : 
   - Création d'un bouton jaune "🛠️ Auto-Corriger les problèmes". 
   - Logique d'affichage conditionnelle : le bouton n'apparaît **que** si la note est en dessous de 100 points ou qu'une anomalie a été trouvée.
2. **Pont Backend (`server.js`)** : 
   - Envoi de l'instruction au serveur NodeJS via Websocket (`options: { AutoFix: true }`), puis passage de l'argument `-AutoFix` dans le lanceur natif Windows PowerShell.
3. **Puissance PowerShell (`Security.psm1`)** :
   - Mise en place du contexte d'état global (`$script:State.AutoFix = $true`).
   - Injection des commandes de corrections actives Windows :
     - **Pare-Feu** : Restauration des profils et réactivation automatique de `Set-NetFirewallProfile`.
     - **UAC** : Altération sécurisée de la clé de registre `EnableLUA` (Valeur de 1).
     - **LLMNR / Autorun USB** : Empoisonnement DNS évité & prévention anti-malware USB via modifications profondes du registre Windows.
     - **SMBv1** : Désactivation sèche par PowerShell afin d'empêcher les failles virales (type EternalBlue).

> **Conclusion** : Nous sommes passés d'un simple auditeur sujet à des arrêts soudains liés au format d'encodage du texte, à un véritable moteur d'assistance stable, doté d'une interface élégante, et capable de réparer tout seul l'hygiène de la machine hôte. Toutes les avancées ont été archivées avec succès dans le fichier d'installation `Sentinel-Maintenance-v4.zip` sur ton bureau.
