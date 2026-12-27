# Publier et vérifier une version stable de Sentinel

[Versions publiques](https://github.com/mathmart-AI/Sentinel/releases) · [Contrôles Windows](https://github.com/mathmart-AI/Sentinel/actions/workflows/ci.yml) · [Validation de l’installateur](https://github.com/mathmart-AI/Sentinel/actions/workflows/validation-windows.yml) · [Contrôle du canal](https://github.com/mathmart-AI/Sentinel/actions/workflows/release-channel.yml)

## Ce que voit le PC

Depuis la 5.6, Sentinel consulte le [dernier enregistrement stable GitHub](https://api.github.com/repositories/1309076352/releases/latest) par l’identifiant permanent du dépôt. La 5.7 effectue cette recherche à l’ouverture, sur vérification manuelle et lors d’une recherche de mises à jour. Le client ne maintient pas de connexion entrante et n’est pas averti instantanément pendant une session ouverte.

La [logique de comparaison](../src/release.rs) accepte les tags numériques `vX.Y.Z` plus récents, pas les brouillons ni les préversions. Avant de lancer le Setup, [le client Windows](../src/windows/release.rs) revérifie l’offre, le fichier, sa taille, son SHA-256 et son marquage Internet. L’utilisateur garde le choix de l’installation ; la relance suit une mise à niveau intégrée réussie. La vérification de provenance ci-dessous est faite côté publication, pas par l’application 5.7. Elle n’est pas une signature Authenticode.

Une modification de `main`, de `master`, du wiki ou du [catalogue](catalogue.md) ne constitue pas une release. Le catalogue des applications et pilotes est indépendant et actualisé toutes les six heures.

## Préparer une publication

1. Choisir une version stable strictement supérieure. Mettre à jour la version Rust et le verrou, les ressources et les guides concernés. Vérifier la [recette Windows](validation-windows.md), notamment la mise à niveau depuis la stable précédente.
2. Sur `main`, attendre les contrôles automatiques puis lancer manuellement **Validation manuelle de Sentinel**. Vérifier la réussite de la compatibilité, des tests natifs et de l’attestation de provenance. Ces contrôles ne remplacent pas les essais sur PC Windows 10 et 11.
3. Noter le SHA exact du commit validé. Récupérer l’artefact **Sentinel-Windows-x64** de cette exécution, sans reconstruire ni modifier les fichiers. Vérifier les sommes. Conserver `master` alignée par avance rapide si utilisée pour la distribution.
4. Préparer une release en brouillon sur un **nouveau tag** `vX.Y.Z` visant ce SHA. Inclure les notes, limites, lien de mise à niveau et les trois fichiers : `Sentinel-Setup-X.Y.Z-x64.exe`, `Sentinel-X.Y.Z-Windows-x64.zip` et `SHA256SUMS.txt`. Attendre la fin des trois transferts avant publication.
5. Une fois la publication décidée, publier la stable avec **Set as latest release**. Ne pas déplacer un tag existant. Un simple tag, un brouillon ou une préversion ne suffit pas pour le canal stable.

## Canaux distincts depuis la 6.0.1

Le [workflow Store](../.github/workflows/store.yml) teste le MSIX de diagnostic. Sa tâche manuelle sur `main` conserve le paquet et les visuels sept jours, sans soumettre de produit. L’attestation de provenance n’est pas un certificat d’installation. Ne pas joindre ce MSIX non signé aux téléchargements de la version complète. Voir le [dossier Partner Center](microsoft-store.md).

## Site de téléchargement

Une nouvelle stable ne nécessite plus de déploiement web. À l’ouverture puis toutes les dix minutes tant que la page reste visible, les accueils de [mathmart.ch](https://mathmart.ch/) et [Sentinel](https://mathmart.ch/sentinel/) consultent le même canal public que l’application. Le script local valide le tag, les trois noms, URL, tailles, états et formats d’empreintes avant de mettre à jour ensemble version, notes, Setup, ZIP et empreintes. Il ne vérifie pas le contenu des binaires. Si GitHub est indisponible, si le contrat change ou si JavaScript est désactivé, le lien pointe sur la page GitHub de la dernière stable, jamais sur une version figée. L’aide et la confidentialité ne font pas cette requête.

Pour modifier la présentation, les captures ou la notice sur une branche stable :

1. Construire avec Python 3.11+ : `python3 tools/site_build.py`, puis `python3 -m unittest discover -s tools` et `node --test tools/test_site_release.mjs` (Node 22+). Prévisualiser uniquement `dist/site`. Le site ne partage pas de code avec le dashboard historique dans `web/`.
2. Sauvegarder les fichiers publics en ligne. Le ZIP `dist/Sentinel-site-X.Y.Z.zip` contient **seulement** le sous-dossier `sentinel/`. Déployer son contenu, sans dossier intermédiaire ni fichiers cachés, puis retirer le ZIP du serveur. Vérifier les pages en HTTPS avant de déployer `dist/site/index.html` séparément si l’accueil doit aussi afficher Sentinel. Ne jamais envoyer tout `dist/`, les sources ou un fichier de configuration.
3. Contrôler les deux accueils, les liens vers la stable et le repli sans réseau vers GitHub. Vérifier la navigation au clavier, le thème, les liens d’aide et la notice dans les deux langues. Les captures sont des exemples issus des tests de rendu avec `SENTINEL_UI_TEST_DIR`, pas des relevés des utilisateurs.

## Contrôle après publication

Le [workflow du canal](../.github/workflows/release-channel.yml) s’exécute pour une publication stable (`release.published`) ou manuellement sur `main`. Il ne modifie ni le dépôt ni la release.

- Le contrôle Linux interroge le même point d’accès public que l’application. Il attend brièvement la propagation du tag attendu, vérifie les téléchargements, leurs empreintes, le contenu exact du ZIP et la provenance GitHub des deux artefacts pour le commit du tag et le workflow Windows sur `main`.
- Une VM Windows utilise ensuite le code client de la même révision de `main` que le contrôle Linux, vérifie la détection depuis les versions 5.6 à 6.2.0 (dont la 5.8 Preview 1) puis depuis la version courante, télécharge le Setup dans un dossier temporaire et vérifie son marquage et son intégrité. **Elle ne l’exécute pas.** La validation antérieure à la publication reste nécessaire pour l’installation et la relance.
- Ce contrôle vient **après** la publication. En cas d’échec, examiner les résultats, vérifier le tag et les artefacts et corriger la diffusion. Ne pas présenter un échec réseau comme une validation. Si besoin, republier sous une version supérieure après validation.
- Si une future automatisation publie par `GITHUB_TOKEN`, [GitHub peut ne pas déclencher un second workflow](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow). Déclencher explicitement le contrôle depuis `main` et vérifier son résultat. Ne pas partager le secret du catalogue avec cette tâche.

### Relancer sans publier

Exemple pour la 6.3.0 après publication. Omettre le paramètre de tag du workflow pour vérifier la stable en cours.

```sh
gh workflow run release-channel.yml --ref main -f expected_tag=v6.3.0
```

Localement, avec Python 3.11+ et GitHub CLI récent authentifié pour les attestations :

```sh
python3 -m unittest discover -s installer -p 'test_release_channel.py'
python3 installer/release_channel.py --expected-tag v6.3.0
```

Le script ne lance pas l’installateur. Il utilise un répertoire temporaire pour les vérifications avec `gh attestation verify`. Ne pas ajouter les téléchargements au dépôt.
