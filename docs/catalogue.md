# Catalogue signé de Sentinel 5.7

**Depuis Sentinel 5.6**, ouvrez **Mises à jour → Vérifier la version de Sentinel** ou acceptez la proposition à l’ouverture. Sur une version antérieure ou pour une première installation, utilisez le [Setup Windows x64](https://github.com/mathmart-AI/Sentinel/releases/download/v5.7.0/Sentinel-Setup-5.7.0-x64.exe). Le [ZIP](https://github.com/mathmart-AI/Sentinel/releases/download/v5.7.0/Sentinel-5.7.0-Windows-x64.zip) contient le même Setup. [Installation et vérification](../README.md#sur-le-pc-windows).

## Sur votre PC

La synchronisation du catalogue récupère la liste de versions et les informations nécessaires aux contrôles. Elle ne lance **ni installation, ni analyse de la machine, ni redémarrage**. L’ouverture reste sur la vue d’ensemble.

1. Ouvrez **Mises à jour**, puis cliquez sur **Actualiser**. Cette recherche compare les versions installées aux offres disponibles. La date UTC indique la publication du catalogue, pas la dernière analyse du PC.
2. Choisissez **Tout mettre à jour** pour le lot admissible ou cochez les éléments voulus puis **Installer la sélection**. Pour exclure un logiciel, utilisez la deuxième méthode. **Applis disponibles** ne vise que les applications.
3. Vérifiez le nom, les versions et la source. **Éditeur vérifié** indique un téléchargement direct. **WinGet + secours éditeur** donne priorité à WinGet. Le relais n’est utilisé qu’en cas de fichier introuvable (HTTP 404) ou d’échec de lancement identifié. Il faut que le même paquet éditeur ait été présenté et confirmé. Une annulation, une incompatibilité ou une empreinte incorrecte ne déclenchent pas ce relais.
4. Après confirmation, Sentinel contrôle le paquet puis la version effectivement déclarée. Un redémarrage demandé par Windows peut suspendre le lot. Si une offre reste visible, vérifiez le rapport dans **Historique → Ouvrir le dossier** (`%LOCALAPPDATA%\SentinelMaintenance`).

![Sélection d’une offre éditeur parmi celles de WinGet, sur des données de démonstration](images/5.7/offres.png)

![Aperçu de la mise à jour iVCam sur des données de démonstration](images/5.7/confirmation.png)

Les images sont des rendus de test. Une fiche du catalogue ne correspond pas nécessairement à un logiciel installé, ni à une mise à jour pour votre appareil.

## Couverture et limites

Les catalogues WinGet, Microsoft Store et Windows Update continuent de fonctionner indépendamment de ce complément. Le nombre d’offres dépend du compte, des logiciels, des pilotes déjà actifs, de Windows et de ses stratégies.

- **Applications** : au lancement de la 5.7, sept produits et dix fiches x64 : iVCam, GeForce NOW, WinRAR (français, allemand, italien, anglais), Git, WinMerge, Notepad++ et LocalSend. La sélection croise l’identifiant du produit, l’éditeur, la version, le type d’installation et, le cas échéant, la langue. La langue n’est pas déduite du pays. GeForce NOW est une application du compte, pas un pilote GeForce.
- **Éditions particulières** : un exécutable G HUB signé et déjà à jour peut expliquer un ancien numéro encore présent dans Windows. Sentinel ne remplace pas automatiquement [Logitech Gaming Software](https://support.logi.com/hc/en-150/articles/6330838442903-Logitech-Gaming-Software) par G HUB. Pour un MSI Webex Meetings incompatible, vérifiez l’édition de votre [site Webex](https://help.webex.com/en-us/article/4oqmiw/Upgrade-Cisco-Webex-Meetings-Using-the-Microsoft-Windows-Installer-MSI).
- **Pilotes** : deux composants Wi-Fi Intel, Bluetooth, Ethernet, MEI, et trois composants NVIDIA (affichage, audio HD et audio virtuel). [Périmètre, licences et restauration](pilotes.md). L’index initial regroupe 1 071 identifiants matériels génériques, dont 893 pour le Wi-Fi. Ces nombres ne préjugent pas du résultat sur un PC particulier. Les BIOS, firmwares et variantes non reconnues ne sont pas forcés.

### Si une offre manque ou revient

- **Accès éditeur désactivé** : vérifiez l’heure Windows et le message du catalogue. Un appareil géré, une politique Windows Update ou App Installer, une source WinGet non reconnue ou des épinglages présents ou impossibles à vérifier peuvent bloquer les téléchargements directs. Les politiques et blocages ne sont pas modifiés. Quand l’accès direct est bloqué pour un épinglage, WinGet reste maître de ses propres règles. En cas de doublon, d’édition incertaine ou de version illisible, Sentinel ne devine pas quel fichier installer.
- **En pause** : les lots n’insistent pas sur une tentative identique pendant au plus 24 h. Une autre version ou un autre paquet éditeur contrôlé peut être proposé sans attendre. Après avoir corrigé le problème, vous pouvez aussi cocher l’application séparément puis choisir **Installer la sélection**.
- **Cas concret** : dans la première édition publique du catalogue 5.7, WinRAR français et italien sont en 7.23, anglais et allemand en 7.30. Le 7.30 anglais n’est pas une mise à jour française. Une version différente sur le site d’un autre pays ne suffit pas pour autoriser le changement d’édition.
- **Autorisations** : ouvrez Sentinel normalement. Une session de maintenance peut servir à plusieurs opérations. Si l’administrateur indiqué est un autre compte, les offres éditeurs pour tout le PC sont écartées. Un programme tiers peut encore demander une confirmation Windows.
- **Recherche partielle** : l’inventaire Windows et le nombre d’offres sont deux choses différentes. Le catalogue complémentaire ne déduit jamais une adresse de téléchargement d’un nom de programme, d’une commande de désinstallation ou d’un lien dans le registre.

## Comment fonctionne le cycle de six heures ?

1. [GitHub Actions](https://github.com/mathmart-AI/Sentinel/actions/workflows/catalog.yml) interroge les sources publiques sur Windows à **00:17, 06:17, 12:17 et 18:17 UTC**. L’horaire est [indicatif](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule) : GitHub peut différer des exécutions et désactiver la planification d’un dépôt public inactif pendant 60 jours. L’ordinateur personnel n’a pas à rester allumé.
2. Un traitement séparé vérifie les règles et la révision précédente, signe les données et avance la branche [catalog-v1](https://github.com/mathmart-AI/Sentinel/tree/catalog-v1). Ce n’est ni une release de Sentinel ni un dépôt de binaires. Une source momentanément indisponible peut donner une édition partielle ou le maintien d’un pilote de référence. Une publication refusée laisse la révision précédente en place.
3. Sentinel vérifie le [fichier public](https://raw.githubusercontent.com/mathmart-AI/Sentinel/catalog-v1/sentinel.v1) à l’ouverture puis toutes les six heures tant qu’il reste ouvert, y compris après une veille prolongée. Après une erreur, il réessaie au bout de 15 minutes. **Actualiser** force une vérification sauf si une tentative remonte à moins de 30 secondes. La synchronisation ne change pas les cases cochées ; relancez **Actualiser** pour recalculer la liste proposée.
4. Le client vérifie la signature Ed25519 avec la [clé publique intégrée](../catalog/public-key.hex), la taille (2 Mio au maximum), les dates, les champs autorisés et les identités. Il rejette une révision plus ancienne que celle retenue. Une copie valide peut servir jusqu’à son expiration (72 h après publication). Le cache du compte est `%LOCALAPPDATA%\SentinelMaintenance\catalogue-v1.signed`. En son absence ou après expiration, WinGet, Windows Update et l’index de pilotes intégré restent utilisables selon leur disponibilité. Installer un paquet en ligne demande une connexion.
5. Les opérations administrateur relisent les données publiques indépendamment du cache du compte. L’inventaire et les références du PC ne sont pas envoyés au générateur du catalogue ; la consultation des autres services et les téléchargements restent des opérations réseau. Les fichiers restent hébergés chez leurs fournisseurs. Sentinel vérifie la provenance, la taille et l’empreinte SHA-256, ainsi que l’organisation signataire Authenticode pour les applications et le catalogue Windows associé au fichier INF pour les pilotes. Une fiche ne peut pas contenir un script libre. La signature du catalogue ne constitue pas un certificat Authenticode pour le Setup Sentinel.

## Ajouter un produit sans republier Sentinel

Les versions stables des produits **déjà reconnus** sont recherchées automatiquement. Un nouveau logiciel n’est pas approuvé automatiquement sur la seule foi de son nom. Une nouvelle fiche compatible nécessite une revue du catalogue, pas une compilation du Setup.

1. Pour une application, complétez [apps.json](../catalog/apps.json) : identifiant WinGet, nom, éditeur et clé de produit tels que déclarés par Windows, portée, architecture, langue, organisation signataire, moteur et règle de téléchargement officielle. Appuyez-vous sur un exemple existant, par exemple WinMerge pour un installateur Inno Setup x64 hébergé par le projet sur GitHub. Vérifiez l’absence de changement d’édition et les versions installées sur un compte de test, puis testez le mode silencieux dans une VM jetable. N’ajoutez pas de ligne de commande distante.
2. Pour les pilotes, utilisez les [références examinées](../assets/driver-models.txt), les [paquets de base](../catalog/drivers.json) et les [fournisseurs](../catalog/providers.py). Vérifiez que l’identifiant exact apparaît dans le bon INF, ainsi que l’architecture et les versions de Windows. Le fournisseur Wi-Fi Intel peut intégrer de nouveaux sous-systèmes depuis les INF vérifiés. Pour les autres familles la liste des modèles reste soumise à revue.
3. Vérifiez [la génération](../catalog/build.py) et [la politique de publication](../catalog/sign.mjs). Tests locaux sans installation, depuis la racine :

   ```text
   python -m unittest discover -s catalog
   node catalog/test_sign.mjs
   ```

   Sous Windows, pour produire et contrôler un candidat **sans signer ni publier** :

   ```powershell
   $candidate = Join-Path $env:TEMP ("sentinel-" + [guid]::NewGuid() + ".json")
   python catalog/build.py $candidate
   node catalog/sign.mjs $candidate
   ```

4. Examinez les avertissements et le contenu du candidat, ajoutez un test du nouveau cas puis intégrez les règles revues sur `main`. Le [workflow catalogue](../.github/workflows/catalog.yml) les utilisera au cycle suivant. Lancez manuellement **Catalogue signé des applications et pilotes** sur `main` pour publier plus tôt. Relisez le nombre de fiches et les omissions dans Actions, puis effectuez les [contrôles Windows](validation-windows.md). La clé privée appartient uniquement à l’environnement GitHub restreint `sentinel-catalog-v1` ; elle n’est pas nécessaire aux tests.

Un nouveau domaine de téléchargement, un moteur d’installation inconnu, une famille de pilote non prise en charge, une rotation de clé publique ou un nouveau format incompatible demandent une nouvelle version du client.
