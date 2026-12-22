# Lire un diagnostic Sentinel 5

**Diagnostics → Diagnostic complet** réutilise les droits autorisés à l’ouverture. En session standard, cliquez sur **Activer les droits** si vous souhaitez lancer cet audit. Les mesures peuvent solliciter les disques plusieurs minutes. La lecture des réglages et des sauvegardes du compte reste dans la session de la personne qui a ouvert Sentinel, même si un autre compte valide la demande Windows. Le rapport reste sur ce PC.

L’outil n’installe rien et ne change aucun réglage pendant le diagnostic. Il n’exécute pas de recherche de virus, ne vérifie pas chaque fichier système et ne contacte pas le catalogue de mises à jour. Utilisez les pages **Sécurité**, **Entretien** et **Mises à jour** pour ces actions distinctes. Le bilan d’accueil, qui calcule des indices, est lui aussi séparé du diagnostic.

## Que faire selon le résultat ?

| Observation | Action à privilégier |
| --- | --- |
| Défaillance de disque, bloc défectueux ou erreur NTFS | Sauvegarder d’abord. Relever le numéro, la date et la source dans l’Observateur d’événements. Vérifier le disque concerné, y compris les autres volumes. Ne pas optimiser. |
| Menace active | Ouvrir Sécurité Windows ou l’antivirus actif. Une ancienne détection dans le journal n’a pas la même signification. |
| Redémarrage demandé | Enregistrer son travail, redémarrer quand on est prêt, puis refaire le bilan. Sentinel ne redémarre pas le PC. |
| Arrêt inattendu, écran noir ou jeu qui se ferme | Comparer les heures avec l’Historique de fiabilité, les mises à jour et les changements matériels. [Kernel-Power 41 ne désigne pas nécessairement la cause](https://learn.microsoft.com/en-us/troubleshoot/windows-client/performance/event-id-41-restart). |
| Charge CPU ou mémoire élevée | Comparer au repos, puis pendant la charge habituelle. Examiner le démarrage et le Gestionnaire des tâches avant de changer de profil. |
| Lecture impossible ou fonction absente | Vérifier les droits, l’édition de Windows et la disponibilité du fournisseur. Un échec de mesure n’est ni une infection ni une validation. |

Le rapport complet privilégie les alertes, les échecs de collecte et les réglages à vérifier. Décochez **À examiner** pour rechercher aussi dans les informations et les résultats validés. Exemples : `HideFileExt`, `4101`, `Fragmentation`, `Defender`. Le champ cherche dans le titre et le détail. Les raccourcis ne font qu’ouvrir une page ou un outil connu, sans exécuter de correctif. **Historique** permet de revoir ou copier un rapport. Relisez-le avant de le partager.

## Registre et protections

Les [règles du registre](../src/checks.rs) examinent 53 valeurs de sécurité et 12 de performance. La valeur, la ruche et le chemin sont visibles dans le rapport. Une absence peut correspondre à un choix par défaut ou à une politique appliquée ailleurs. Une valeur illisible, d’un autre type ou hors plage n’est pas assimilée à zéro. Il ne s’agit pas d’une certification de conformité.

- Comptes et [contrôle de compte utilisateur](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/user-account-control/settings-and-configuration/), verrouillage, [protection LSA](https://learn.microsoft.com/en-us/windows-server/security/credentials-protection-and-management/configuring-additional-lsa-protection), restrictions anonymes et anciennes méthodes d’authentification.
- [Signature SMB](https://learn.microsoft.com/en-us/windows-server/storage/file-server/smb-signing), SMBv1, résolution de noms, [gestion distante WinRM](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-remotemanagement), Bureau à distance et authentification NLA. L’audit tient compte de la priorité de la stratégie RDP sur le réglage local.
- [Installation MSI avec élévation](https://learn.microsoft.com/en-us/windows/win32/msi/alwaysinstallelevated) : les deux ruches sont examinées ensemble. SmartScreen, [pièces jointes](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-attachmentmanager), supports amovibles, extensions, restauration et [stratégies Windows Update](https://learn.microsoft.com/en-us/windows/deployment/update/waas-wu-settings).
- **Sécurité → Audit avancé** complète ces lectures avec les états de Defender, les règles par défaut des trois profils de [pare-feu](https://learn.microsoft.com/en-us/windows/win32/api/netfw/nf-netfw-inetfwpolicy2-get_defaultinboundaction), BitLocker sur le volume Windows, TPM, Credential Guard et intégrité mémoire. Ces règles par défaut ne décrivent pas chaque exception réseau.
- Quand Defender est actif, Sentinel examine jusqu’à 17 [états](https://learn.microsoft.com/en-us/powershell/module/defender/get-mpcomputerstatus) et [préférences supplémentaires](https://learn.microsoft.com/en-us/powershell/module/defender/set-mppreference) : protection contre les falsifications, analyse comportementale, téléchargements, scripts, archives, protection réseau et dossiers contrôlés, par exemple. Le mode audit n’équivaut pas au blocage.

### Corriger une préférence ou l’annuler

1. **Profils → Options de maintenance**. Le volet apparaît lorsqu’un changement ou une restauration peut être proposé.
2. Choisissez **Afficher les extensions** ou **Désactiver la lecture automatique**. Vérifiez le changement proposé et confirmez une seule action. Les deux écritures sont limitées au compte courant, à `HideFileExt` et à [`DisableAutoplay`](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common).
3. Pour annuler, actualisez les profils avec le même compte et choisissez **Restaurer…**. Une valeur absente au départ redevient absente. Il peut être nécessaire de rouvrir l’Explorateur ou la session.

Sentinel écrit et relit la sauvegarde dans `HKCU\Software\SentinelMaintenance\PreferencesV1` avant tout changement. En cas d’interruption ou de valeur inattendue, utilisez **Actualiser les profils**. Ne supprimez pas la sauvegarde. Ces deux préférences sont indépendantes des profils de jeu. Aucun nettoyeur général de clés ni modification de stratégie de sécurité.

## Événements : portée et limites

L’[API des journaux Windows](https://learn.microsoft.com/en-us/windows/win32/wes/consuming-events) fournit les événements des sept derniers jours. Sentinel conserve uniquement la source, le numéro, la date, le niveau et les agrégats, sans le corps des messages, les noms de comptes ni les identifiants de sécurité des événements.

- **Système** : erreurs, événements critiques et avertissements, dont stockage, pilote graphique, matériel WHEA, alimentation et services.
- **Application** : erreurs et événements critiques, dont arrêts et applications bloquées.
- **Sécurité** : [numéros ciblés](https://learn.microsoft.com/en-us/windows-server/identity/ad-ds/plan/appendix-l--events-to-monitor) 1102, 4625, 4719, 4720, 4732 et 4740. Des échecs de connexion ne prouvent pas à eux seuls une intrusion.
- **Defender** et **Windows Update** : erreurs, événements critiques et avertissements. Le canal Defender inclut aussi certaines [détections, actions et modifications de protection](https://learn.microsoft.com/en-us/defender-endpoint/troubleshoot-microsoft-defender-antivirus).

Chaque canal est limité aux 256 événements correspondants les plus récents et aux 12 groupes prioritaires. Le rapport signale les limites atteintes. Les répétitions sont regroupées par journal, fournisseur et identifiant, pas par cause certaine. Un canal absent, désactivé ou inaccessible ne prouve rien sur les événements antérieurs. Aucun journal n’est vidé.

- Un événement [WHEA](https://learn.microsoft.com/en-us/windows-hardware/drivers/whea/whea-hardware-error-events) mérite un examen matériel. Le numéro et la date ne permettent pas d’incriminer un composant ou d’établir un lien avec un arrêt.
- Les [événements DistributedCOM 10016](https://learn.microsoft.com/en-us/troubleshoot/windows-client/application-management/event-10016-logged-when-accessing-dcom) courants ne motivent pas une modification des autorisations. En cas de délais [DNS](https://learn.microsoft.com/en-us/troubleshoot/windows-client/networking/troubleshoot-dns-client-resolution-issues) répétés, comparer les heures avec les symptômes.
- [TPM-WMI 1801](https://support.microsoft.com/en-us/servicing/os/windows/2022/06/secure-boot-db-and-dbx-variable-update-events) concerne le déploiement des certificats de démarrage sécurisé. Ne pas effacer le TPM en réponse à cet événement.
- Le code [Defender 1002](https://learn.microsoft.com/en-us/defender-endpoint/troubleshoot-mdav-scan-issues) indique une analyse interrompue. Le même numéro dans le journal Application peut avoir un sens différent.
- Le rapport de recherche inclut jusqu’à cinq tentatives en échec ou interrompues parmi les 50 dernières entrées de [l’historique Windows Update](https://learn.microsoft.com/en-us/windows/win32/api/wuapi/nn-wuapi-iupdatehistoryentry). Vérifier la date, le titre et le code ; un essai ultérieur a pu réussir.

## Performances et stockage

- La [charge CPU](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getsystemtimes) est une mesure ponctuelle d’au moins une seconde. L’occupation mémoire, le fichier d’échange, les processus, le démarrage, l’alimentation et la batterie dépendent des données du PC. Les 12 réglages couvrent également le mode Jeu, les captures, le GPU, la transparence, le démarrage rapide, la pagination et l’assistant de stockage. Pas de promesse de FPS, de fermeture de processus ou de désactivation de protections.
- Sentinel examine les volumes fixes locaux avec lettre, leur état et l’espace disponible. Il affiche, si le support les expose, des [compteurs de fiabilité](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter) : température et limite fournie, usure, heures sous tension, erreurs non corrigées. Les compteurs peuvent manquer sur VM, RAID ou certains contrôleurs. L’alerte dès 90 % d’usure est une précaution de Sentinel, pas un pronostic de panne.
- La [mesure WMI](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/vdswmi/defraganalysis-method-in-class-win32-volume) donne la [proportion de fichiers fragmentés](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/vdswmi/win32-defraganalysis). À défaut, `defrag /A /V` peut fournir la proportion d’espace fragmenté si la sortie française ou anglaise est reconnue. Les deux taux ne sont pas interchangeables. Une valeur indisponible n’est pas remplacée par 0 %.
- L’analyse ne déclenche ni défragmentation ni TRIM. Pour **Optimiser le disque**, Sentinel contrôle de nouveau le volume système, le redémarrage, la [santé des disques physiques](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-physicaldisk) et les compteurs disponibles. Il relit aussi les [alertes de stockage](https://learn.microsoft.com/en-us/troubleshoot/windows-server/backup-and-storage/troubleshoot-data-corruption-and-disk-errors) du journal Système sur sept jours, indépendamment de l’échantillon général. Si un événement Disk 7 ou NTFS 55, 98 ou 140 de niveau critique, erreur ou avertissement est trouvé, ou si cette lecture est incomplète, l’optimisation est refusée. Ce choix prudent peut bloquer le traitement même pour un autre disque. Après confirmation et contrôles, seul le volume Windows est passé à [`defrag /O`](https://learn.microsoft.com/fr-fr/windows-server/administration/windows-commands/defrag).
- Dans **Entretien**, [l’analyse des composants](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/determine-the-actual-size-of-the-winsxs-folder) indique le nombre de paquets récupérables, pas un gain en Go. Le bouton de nettoyage exige une recommandation explicite, un nombre positif et un nouvel examen identique. Un redémarrage en attente empêche l’opération. [Ce nettoyage est irréversible](https://learn.microsoft.com/en-us/windows-hardware/manufacture/desktop/clean-up-the-winsxs-folder). Ne supprimez pas manuellement le contenu de WinSxS.
