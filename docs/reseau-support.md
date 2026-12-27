# Réseau et calendrier Windows · édition GitHub 6.3.0

Dans **Diagnostics**, choisissez une des deux cartes. Elles fonctionnent avec le compte courant, indépendamment du diagnostic complet qui peut demander une autorisation. Les résultats restent dans l’historique local des diagnostics, sans les identifiants réseau. Il n’y a ni changement de configuration ni envoi de rapport.

## Réseau local → Mesurer les liaisons

Une seconde sépare deux lectures des compteurs [IP Helper de Windows](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/ns-netioapi-mib_if_row2). Les interfaces sont appariées en mémoire. Le numéro affiché est un numéro de ligne pour ce relevé, pas un identifiant persistant.

- **Liaison** : vitesses de réception et d’émission annoncées par le pilote. Une valeur indisponible ne signifie pas que le débit est nul.
- **Trafic** : variation d’octets pendant l’intervalle réellement observé, indiquée en bits par seconde. Sans trafic il est normal de voir 0. Une interface active ne prouve pas l’accès à Internet. Les liaisons virtuelles peuvent compter le même trafic : aucune somme inter-interfaces.
- **Erreurs et paquets écartés** : différence sur l’intervalle, réception et émission réunies. Refaites la mesure si le problème se répète. Une baisse de compteur, une interface apparue ou une pause excessive rendent la mesure indéterminée.
- Au plus 16 liaisons détaillées, les erreurs en premier. Les interfaces de bouclage sont exclues. Aucune adresse IP/MAC, aucun nom de réseau ni identifiant de carte n’est ajouté au résultat. Le diagnostic n’envoie pas de requête et n’inspecte pas le contenu du trafic.

## Prise en charge de Windows → Vérifier le support

Sentinel lit le type d’installation, la famille d’édition, le numéro de build et sa révision. La vue d’ensemble inclut aussi le calendrier. La table est embarquée, pas téléchargée ; sa date de révision figure à l’écran. Les échéances sont signalées dès 90 jours avant la fin. Une date future ne veut pas dire que Windows est à jour.

Une combinaison inconnue, une version de développement non répertoriée ou un serveur ne reçoit pas par approximation le calendrier d’un autre produit. Les builds identiques peuvent correspondre à des échéances différentes pour les familles Famille/Pro, Entreprise/Éducation, Entreprise LTSC et IoT Entreprise LTSC. Le calendrier hors ESU indique la dernière date applicable, support étendu du produit compris le cas échéant.

**Windows 10 22H2** : la révision est comparée au niveau mensuel de novembre 2025 (19045.6575, KB5068781). Cela ne prouve ni l’installation d’un KB précis, ni l’inscription aux mises à jour de sécurité étendues, ni une licence active. Les dates ESU sont des limites de programme selon l’éligibilité. Vérifiez le statut dans Windows Update ou auprès de votre organisation. Sentinel ne lit ni clé produit ni compte Microsoft.

### Sources à contrôler lors de chaque mise à jour des dates

- [Versions Windows client et canaux LTSC](https://learn.microsoft.com/en-us/windows/release-health/supported-versions-windows-client), [Windows 11](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information), [historique Windows 10](https://learn.microsoft.com/en-us/windows/release-health/release-information/).
- Cycles Windows 11 [Famille / Pro](https://learn.microsoft.com/en-us/lifecycle/products/windows-11-home-and-pro) et [Entreprise / Éducation](https://learn.microsoft.com/en-us/lifecycle/products/windows-11-enterprise-and-education) ; Windows 10 [Famille / Pro](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-home-and-pro) et [Entreprise / Éducation](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-enterprise-and-education).
- [ESU particuliers en Suisse](https://www.microsoft.com/fr-ch/windows/extended-security-updates) et [échéances des extensions pour les organisations](https://learn.microsoft.com/en-us/lifecycle/faq/extended-security-updates/).

Pour la recette sur PC : comparer à **winver**, vérifier le canal de maintenance, puis comparer les liaisons au Moniteur avec et sans trafic. Les tests de CI sur Windows Server vérifient la lecture des interfaces et l’exclusion du calendrier client, pas un abonnement ESU.
