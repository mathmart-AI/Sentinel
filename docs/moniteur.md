# Moniteur de performance : décision de conception

[Étape 6.1](https://github.com/mathmart-AI/Sentinel/issues/4) · [Calendrier](../ROADMAP.md) · **Proposition, non livrée en 5.7.**

**HWiNFO ne sera pas un prérequis.** La page devra rester utile sur une installation Windows 10 ou 11 x64 sans outil tiers. La 5.7 montre des relevés ponctuels ; l’objectif ici est de suivre leur évolution et le coût de la collecte.

## Sources envisagées

| Données | Premier choix | Limite visible |
| --- | --- | --- |
| CPU, RAM, débits des volumes et interfaces réseau | API Windows et [compteurs PDH](https://learn.microsoft.com/en-us/windows/win32/perfctrs/using-the-pdh-functions-to-consume-counter-data) | Certains débits demandent deux échantillons. Ne pas traiter le premier comme un zéro. |
| Moteurs GPU, mémoire dédiée et partagée | Compteurs Windows par adaptateur si disponibles ; [WDDM 2.0 ou supérieur](https://devblogs.microsoft.com/directx/gpus-in-the-task-manager/) | Ne pas additionner naïvement les pourcentages des moteurs. Éviter de compter deux fois la mémoire partagée. |
| État et température de stockage, usure, batterie | Réutiliser les fournisseurs actuels, dont les [compteurs de fiabilité](https://learn.microsoft.com/en-us/windows-hardware/drivers/storage/msft-storagereliabilitycounter) si exposés | Les ponts USB, certains pilotes ou la politique Windows peuvent masquer des valeurs. Une température de disque ne mesure pas celle du CPU. |
| Température CPU/GPU, ventilation, puissance | Connecteur facultatif d’un fournisseur compatible, après vérification de ses droits d’utilisation | Ne pas présenter une zone thermique générique comme une sonde précise du processeur. Ne pas promettre de capteur universel. |
| Temps d’image et FPS | Étude séparée en 6.2 avec [PresentMon](https://github.com/GameTechDev/PresentMon), sur demande | L’activité GPU n’est pas une mesure de FPS. |

## Fournisseurs optionnels

- **HWiNFO** : envisager une lecture de la mémoire partagée uniquement si le logiciel est déjà présent, compatible et activé par l’utilisateur. En version non Pro, [la mémoire partagée est limitée à 12 heures](https://www.hwinfo.com/licenses/) et sa réactivation est manuelle. Afficher l’expiration sans forcer de redémarrage. Vérifier les conditions du [SDK](https://www.hwinfo.com/sdk/) et de la distribution avant intégration ; ne rien inclure d’office.
- **[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)** : autre piste à comparer pour la couverture matérielle, les dépendances .NET, la licence et les droits nécessaires. Aucune installation automatique de pilote pour alimenter des graphiques.
- Une extension ne doit pas nécessiter la présence d’un service permanent pour utiliser la base. Si elle disparaît, conserver les courbes natives et marquer sa dernière valeur comme périmée.

## Prototype et critères de décision

1. Introduire des échantillons typés : source, composant, unité, horodatage monotone et état (disponible, accès refusé, non exposé, interrompu). Garder séparées l’identité interne et l’étiquette affichée.
2. Collecte Rust hors du fil de l’interface, sans monopoliser le verrou de maintenance. Cible de départ : une lecture par seconde pour la vue, une par minute pour les compteurs lents. Conserver au plus quinze minutes en mémoire ; réduire la collecte une fois la vue masquée. Pas d’historique persistant ni de télémétrie par défaut.
3. Vérifier les noms de compteurs sur Windows français et anglais. Tester les variations d’instances, le changement de carte réseau, le retrait d’un disque et la reprise de veille. Un compteur réinitialisé ne doit pas produire de pic artificiel.
4. Comparer les moyennes sur une même fenêtre de temps avec le Gestionnaire des tâches, en documentant la définition de chaque métrique. Sur portable et fixe, mesurer le surcoût CPU et mémoire à vide puis sous charge, vue active et réduite, pendant une heure. Ne fixer de seuil de livraison qu’après ces mesures.
5. Premier lot livrable sans extension : graphiques natifs, légendes, unités et raisons d’indisponibilité. Évaluer séparément toute extension avec et sans fournisseur installé, en compte standard, sans désactiver de protections.
