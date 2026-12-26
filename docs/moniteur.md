# Moniteur matériel

[Étape 6.1](https://github.com/mathmart-AI/Sentinel/issues/4) · [Calendrier](../ROADMAP.md) · [Validation Windows](validation-windows.md) · **Disponible dans la 6.1 sur GitHub. Absent du MSIX 6.0.1.**

**HWiNFO n’est pas requis.** Ouvrez **Moniteur** dans l’édition de bureau 6.1 ou dans une version de test 6.1 du diagnostic. Sentinel lit uniquement les compteurs locaux. Le moniteur ne lance ni installation ni maintenance ; il ne demande pas les droits administrateur. Vous pouvez l’ouvrir pendant une autre opération et revenir au suivi de celle-ci.

**Développement bureau 6.3** · [Températures et applications](activite.md) ajoute une vue distincte avec suivi local facultatif sur sept jours. Les règles ci-dessous décrivent les courbes globales et les essais temporaires.

## Lire les courbes

- Choisissez **1 min**, **5 min** ou **15 min**. Le bord droit représente le relevé le plus récent lorsque la collecte est à jour. Le pic correspond au maximum mesuré dans la durée choisie, avec son heure. Survolez la courbe pour consulter une mesure réelle, et le libellé de la mesure pour connaître sa source.
- Le processeur, le GPU et la batterie utilisent une échelle de 0 à 100 %. La RAM va de zéro à la capacité physique. Les autres courbes vont de zéro à leur propre pic. Comparez les chiffres, pas la hauteur de deux débits. Les unités Ko, Mo et Go suivent les multiples de 1 024 utilisés dans Sentinel ; les débits sont en **octets**, pas en bits.
- **Pause** fige le dernier relevé et son historique. **Reprendre** réamorce les compteurs. **Effacer les courbes** vide les données du moniteur en mémoire ; en direct la collecte repart tout de suite. Aucun fichier du PC n’est effacé.
- Hors essai chronométré, au changement de page ou à la réduction de la fenêtre, Sentinel suspend les nouvelles demandes. Une lecture déjà en cours peut se terminer ; son résultat tardif est écarté. La perte du focus seule n’arrête pas une fenêtre sur un deuxième écran.
- Un deuxième relevé est indispensable pour les variations. Une réinitialisation de compteur, une interruption de plus de trois secondes ou une veille n’est pas un zéro. Les tracés reprennent sans relier artificiellement les points. Un périphérique disparu perd son historique ; deux interfaces de même nom sont distinguées par leur identifiant Windows.

## Comparer deux essais

1. Choisissez une durée, ouvrez **Comparer**, puis **Lancer A**. Le premier relevé marque le départ : son intervalle pourrait précéder le clic et n’entre pas dans la moyenne.
2. Vous pouvez réduire la fenêtre et jouer. Seuls les compteurs rapides continuent en arrière-plan. Sur une autre page, un bandeau rappelle le temps écoulé et permet d’arrêter. Une fois la durée atteinte, la collecte hors page s’arrête.
3. Changez un seul réglage et reproduisez la même scène avec **Lancer B**. La durée de A est conservée. **Refaire B** remplace uniquement le deuxième essai s’il réussit.
4. Lisez la moyenne pondérée par durée et le pic. Un CPU passant de 40 % à 33 % donne −7 points, pas −7 %. Les débits et mémoires gardent leurs unités. Une valeur manquante n’est pas un zéro : la durée couverte est indiquée et l’écart est omis si les données sont partielles ou le matériel différent.

Ces mesures concernent tout le PC, y compris les autres applications. Elles ne mesurent ni les FPS ni la latence. Aucun jeu ou profil n’est lancé automatiquement. Une perte de collecte de plus de trois secondes annule l’essai actif, sans toucher aux résultats précédents. **Effacer les essais** et **Effacer les courbes** sont indépendants. Fermer Sentinel efface les deux.

## Ce que mesure Sentinel

| Mesure | Source et interprétation |
| --- | --- |
| CPU | [GetSystemTimes](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getsystemtimes) : temps non inactif sur la somme noyau + utilisateur entre deux lectures. Ce n’est pas une fréquence ni un indice corrigé du turbo. Si Windows utilise plusieurs groupes de processeurs, le moniteur signale la limite plutôt que de présenter un seul groupe comme un total. |
| RAM | Mémoire physique totale moins la mémoire disponible selon GlobalMemoryStatusEx. Ne pas additionner la mémoire partagée du GPU. |
| Disques | Compteurs PhysicalDisk en lecture et en écriture, par instance, sans le total. Les lettres indiquées par Windows ne garantissent pas la correspondance avec un seul volume, notamment en RAID. |
| Réseau | [GetIfTable2](https://learn.microsoft.com/en-us/windows/win32/api/netioapi/nf-netioapi-getiftable2) : octets reçus et envoyés par interface active, hors boucle locale. Les interfaces virtuelles peuvent compter une partie du même trafic : pas de somme globale ni de test Internet. |
| GPU | Charge du moteur le plus actif par adaptateur physique. Les contributions observables des processus sont regroupées par moteur, puis seul le maximum est retenu. La mémoire dédiée et partagée vient des compteurs de l’adaptateur, pas d’une somme par processus. Le nom est rapproché par LUID avec DXGI ; le numéro local n’est pas celui garanti par le Gestionnaire des tâches. Une carte ou une partie de ses compteurs peut manquer. |
| Batterie | Pourcentage restant et indication secteur/charge selon GetSystemPowerStatus. Ce pourcentage ne mesure pas l’usure. |
| Disques : santé et capteurs | Les états MSFT_PhysicalDisk sont lus séparément des mesures de fiabilité (température, usure et erreurs si disponibles). Pas de rapprochement hasardeux entre fournisseurs. L’indisponibilité des compteurs n’implique pas que le disque est sain. |

## Conservation et coût

La cible est une lecture par seconde et une par minute pour les fournisseurs de stockage lents. Les deux collectes travaillent hors du fil de l’interface, avec une seule demande en vol par type. Les compteurs PDH sont demandés par nom anglais indépendant de la langue puis lus par tableau d’instances. Une nouvelle interface démarre sa propre mesure. Les courbes conservent au plus 901 points par série et quinze minutes de **durée mesurée**, pour au plus 64 composants. Les horodatages affichés sont locaux ; les durées sont monotones. L’historique gelé peut rester en mémoire jusqu’à la reprise, l’effacement ou la fermeture.

Le moniteur n’écrit pas de rapports, n’ajoute rien au ZIP d’assistance et n’envoie pas de données. Le contenu d’un écran peut révéler des noms de matériel ou d’interfaces : vérifiez une capture avant de la partager.

## Références et pistes complémentaires

| Données | Premier choix | Limite visible |
| --- | --- | --- |
| CPU, RAM, débits des volumes et interfaces réseau | API Windows et [compteurs PDH](https://learn.microsoft.com/en-us/windows/win32/perfctrs/using-the-pdh-functions-to-consume-counter-data) | Certains débits demandent deux échantillons. Ne pas traiter le premier comme un zéro. |
| Moteurs GPU, mémoire dédiée et partagée | Compteurs Windows par adaptateur si disponibles ; [WDDM 2.0 ou supérieur](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/) | Ne pas additionner naïvement les pourcentages des moteurs. Éviter de compter deux fois la mémoire partagée. |
| État et température de stockage, usure, batterie | Réutiliser les fournisseurs actuels, dont les [compteurs de fiabilité](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter) si exposés | Les ponts USB, certains pilotes ou la politique Windows peuvent masquer des valeurs. Une température de disque ne mesure pas celle du CPU. |
| Température CPU/GPU, ventilation, puissance | Connecteur facultatif d’un fournisseur compatible, après vérification de ses droits d’utilisation | Ne pas présenter une zone thermique générique comme une sonde précise du processeur. Ne pas promettre de capteur universel. |
| Temps d’image et FPS | Depuis la 6.2.0 sur GitHub : [import local de deux captures PresentMon](temps-image.md) sur demande | L’activité GPU n’est pas une mesure de FPS. |

## Fournisseurs optionnels

- **HWiNFO** : envisager une lecture de la mémoire partagée uniquement si le logiciel est déjà présent, compatible et activé par l’utilisateur. En version non Pro, [la mémoire partagée est limitée à 12 heures](https://www.hwinfo.com/licenses/) et sa réactivation est manuelle. Afficher l’expiration sans forcer de redémarrage. Vérifier les conditions du [SDK](https://www.hwinfo.com/sdk/) et de la distribution avant intégration ; ne rien inclure d’office.
- **[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)** : la vue Activité en développement peut lire les sondes compatibles déjà exposées via WMI ; aucune dépendance distribuée. Aucune installation automatique de pilote pour alimenter des graphiques.
- Une extension ne doit pas nécessiter la présence d’un service permanent pour utiliser la base. Si elle disparaît, conserver les courbes natives et marquer sa dernière valeur comme périmée.

## Critères de validation

1. Introduire des échantillons typés : source, composant, unité, horodatage monotone et état (disponible, accès refusé, non exposé, interrompu). Garder séparées l’identité interne et l’étiquette affichée.
2. Collecte Rust hors du fil de l’interface, sans monopoliser le verrou de maintenance. Cible de départ : une lecture par seconde pour la vue, une par minute pour les compteurs lents. Conserver au plus quinze minutes en mémoire ; réduire la collecte une fois la vue masquée. Pas d’historique persistant ni de télémétrie par défaut.
3. Vérifier les noms de compteurs sur Windows français et anglais. Tester les variations d’instances, le changement de carte réseau, le retrait d’un disque et la reprise de veille. Un compteur réinitialisé ne doit pas produire de pic artificiel.
4. Comparer les moyennes sur une même fenêtre de temps avec le Gestionnaire des tâches, en documentant la définition de chaque métrique. Sur portable et fixe, mesurer le surcoût CPU et mémoire à vide puis sous charge, vue active et réduite, pendant une heure. Ne fixer de seuil de livraison qu’après ces mesures.
5. Premier lot livrable sans extension : graphiques natifs, légendes, unités et raisons d’indisponibilité. Évaluer séparément toute extension avec et sans fournisseur installé, en compte standard, sans désactiver de protections.
