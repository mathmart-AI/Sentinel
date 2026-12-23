# Sécurité de Sentinel Maintenance

## Signaler un problème en privé

Utilisez **[Report a vulnerability](https://github.com/mathmart-AI/Sentinel/security/advisories/new)** sur le dépôt officiel. N’ouvrez pas d’issue publique pour une faille potentielle. Si le formulaire est indisponible, demandez un canal confidentiel sans préciser le problème en public.

Indiquez la version de Sentinel, la version de Windows, la fonction concernée, les conditions d’apparition et l’impact observé. Partagez seulement les éléments strictement nécessaires et expurgés. Ne transmettez jamais de clé, de mot de passe, de journal complet, de fichier de configuration personnel ou de sauvegarde du registre.

Pour une difficulté d’utilisation, voir [l’assistance](SUPPORT.md).

## Périmètre

La dernière [version stable publiée](https://github.com/mathmart-AI/Sentinel/releases/latest) pour Windows x64 est la référence pour les correctifs. Précisez aussi les problèmes trouvés sur une version antérieure, le moteur historique v4, les outils de distribution ou le catalogue signé. Le projet ne garantit ni rétroportage sur une version précise ni délai de traitement.

## Vérification d’une version

- Téléchargez le Setup et le ZIP depuis le dépôt officiel. Vérifiez le SHA-256 et, si possible, la [provenance des artefacts](docs/publication.md). Elle ne remplace pas une signature Authenticode de l’éditeur.
- Ne désactivez pas SmartScreen, Defender ou l’UAC. Si la source, la taille, l’empreinte ou la provenance ne correspondent pas, n’exécutez pas le fichier.
- Le catalogue applicatif signé est indépendant des releases. Un rafraîchissement du catalogue n’autorise pas une installation. Voir les [limites de validation](docs/catalogue.md).
