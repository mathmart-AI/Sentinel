# Pilotes complémentaires de Sentinel

**Mises à jour → Pilotes** réunit les offres Windows Update et un [catalogue signé renouvelé toutes les six heures](catalogue.md). Un index local prend le relais quand aucune édition valide n’est disponible. Le catalogue complémentaire ne remplace ni Windows Update ni la prise en charge du fabricant. L’absence d’offre ne veut pas dire que le matériel possède le dernier pilote disponible. Une case grisée et la mention **Hors lot** ont un motif affiché sur la ligne.

## Paquets de référence intégrés à la 5.7

Les paquets restent sur les serveurs d’origine. Sentinel contient des métadonnées, pas les binaires des pilotes. Les versions ci-dessous sont celles des fichiers INF contrôlés, pas nécessairement les plus récentes pour chaque modèle.

| Famille | Version du pilote | Paquet de référence |
| --- | --- | --- |
| Wi-Fi Intel, dont certaines Wireless-AC 9560 (Netwtw08 et Netwtw6e) | 24.90.0.3 | [Intel Wi-Fi IT 24.90.0](https://www.intel.com/content/www/us/en/download/18231/intel-proset-wireless-software-and-wi-fi-drivers-for-it-administrators.html) |
| Bluetooth Intel | 24.80.0.2 | [Catalogue Microsoft](https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid=b9b1babd-e79a-45ff-949a-fe5dc7a14753) |
| Ethernet Intel, dont certaines I219-V | 12.19.2.69 | [Catalogue Microsoft](https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid=a9290182-c860-4817-9271-73a9922480d1) |
| Intel Management Engine Interface (pilote, pas le firmware) | 2603.9.4.0 | [Catalogue Microsoft](https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid=1b7f4c09-3b9c-468c-86f7-e300d29f3605) |
| NVIDIA GeForce de bureau, dont certaines GTX 1060 | 32.0.15.8278 | [NVIDIA 582.78](https://www.nvidia.com/en-us/drivers/details/280034/) |
| NVIDIA HD Audio / Virtual Audio | 1.4.5.7 / 4.65.0.3 | Même paquet NVIDIA ; les composants se cochent séparément. |

La correspondance s’effectue localement selon la classe et les références matérielles génériques de la fiche signée ou de l’[index local](../assets/driver-models.txt), sans envoyer les identifiants à l’éditeur pour construire la liste. Une désignation commerciale identique ne suffit pas. Pour le Wi-Fi, la référence du sous-système doit aussi correspondre ; le catalogue en ligne peut en ajouter à partir des fichiers INF. Pour les autres familles, seules les références examinées sont publiées. Les autres périphériques, notamment les variantes Realtek OEM, restent soumis aux propositions de Windows Update.

## Conditions d’installation

- Windows client x64 à partir du build 19041. Les trois CAB Microsoft de cette table sont réservés ici à Windows 10. Le pilote graphique complémentaire est réservé aux PC identifiés comme fixes et alimentés. L’index est désactivé si Sentinel détecte une source gérée ou une stratégie incompatible, ou ne peut pas vérifier ces conditions.
- La version locale doit être lisible et inférieure à la version proposée. Sentinel vérifie l’état et la signature du pilote actuel, les doublons, les dates et les conflits de matériel. Les migrations Bluetooth depuis les branches 23.10 à 23.50 sont différées selon les [précautions d’Intel](https://www.intel.com/content/www/us/en/download/18649/intel-wireless-bluetooth-for-windows-10-and-windows-11.html).
- Après confirmation, un point de restauration récent doit être vérifiable. Les paquets sont récupérés en HTTPS, avec taille et SHA-256 vérifiés par rapport à la fiche signée ou à l’[index local](../src/drivers.rs). Une modification ou une redirection d’un paquet de pilote entraîne un refus. Le paquet NVIDIA complet représente environ 913 Mo avant extraction ; prévoyez plusieurs Go libres.
- [L’extraction](../src/packages.rs) n’exécute pas le programme téléchargé. Sentinel [vérifie la signature associée au fichier INF](https://learn.microsoft.com/en-us/windows/win32/api/setupapi/nf-setupapi-setupverifyinffilew), redemande l’inventaire et soumet le fichier INF concerné à [DiInstallDriverW](https://learn.microsoft.com/en-us/windows/win32/api/newdev/nf-newdev-diinstalldriverw) sans forcer le remplacement. Windows peut [préférer un autre pilote](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/how-windows-selects-a-driver-for-a-device). La version active et la signature doivent être relues pour confirmer la réussite. Les paquets complémentaires sont préparés avant de changer la connectivité. Les pilotes réseau passent en dernier, Ethernet après le Wi-Fi. Les demandes de redémarrage des installations INF sont regroupées ; un blocage de Windows Update interrompt la suite. Redémarrez si demandé et rouvrez Sentinel pour contrôler les versions.
- Pour toute intervention sur l’affichage ou le réseau, utilisez une session locale et sauvegardez votre travail. Les licences des constructeurs restent applicables.

## Vérification hors ligne pour les contributeurs

Préparez dans un dossier de test les cinq paquets originaux décrits dans [l’index local](../src/drivers.rs) sous les noms `wifi.zip`, `bluetooth.cab`, `ethernet.cab`, `mei.cab` et `nvidia.exe`. Ne les ajoutez pas au dépôt. Définissez `SENTINEL_FIXTURES` sur ce dossier puis exécutez :

```text
cargo test --release --locked inspect_official_archives -- --ignored --nocapture
```

Le test vérifie l’intégrité des paquets, extrait dans un dossier temporaire et rapproche les versions et références de l’index des INF. Il n’installe rien et ne remplace pas un essai sur le matériel concerné.
