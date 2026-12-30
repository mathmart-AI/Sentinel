# Publier et vérifier une version stable de Sentinel

[Versions publiques](https://github.com/mathmart-AI/Sentinel/releases) · [Contrôles Windows](https://github.com/mathmart-AI/Sentinel/actions/workflows/ci.yml) · [Validation de l’installateur](https://github.com/mathmart-AI/Sentinel/actions/workflows/validation-windows.yml) · [Contrôle du canal](https://github.com/mathmart-AI/Sentinel/actions/workflows/release-channel.yml)

## Ce que voit le PC

Depuis la 5.6, Sentinel consulte le [dernier enregistrement stable GitHub](https://api.github.com/repositories/1309076352/releases/latest) par l’identifiant permanent du dépôt. La 5.7 effectue cette recherche à l’ouverture, sur vérification manuelle et lors d’une recherche de mises à jour. Depuis la 6.4, la [veille](veille.md) peut aussi vérifier la stable toutes les six heures pendant une session ouverte. Le client ne maintient pas de connexion entrante.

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

### Mise à jour du site sans accès FTP dans GitHub

Après réussite des contrôles de `main` ou du [canal stable](../.github/workflows/release-channel.yml), le [workflow Vitrine signée de Sentinel](../.github/workflows/site.yml) vérifie que la version correspond à la dernière stable, que son code est celui du tag et que la CI a réussi pour le commit courant. Les pull requests et préversions ne publient rien. Pour relancer : `gh workflow run site.yml --ref main`. Une publication vérifie aussi la distribution et sa provenance, puis produit dix vues synthétiques sur Windows. Aucun relevé du poste de travail n’est publié.

- Le lot contient cinq pages (les deux accueils, l’aide et les deux notices), le CSS et dix PNG. Le manifeste désigne leurs empreintes SHA-256, tailles, tag et commit immuable. La clé privée de signature ECDSA P-256 est un secret GitHub Actions `SITE_SIGNING_V1` (PKCS#8 DER en base64) **de l’environnement** `sentinel-vitrine-v1`, autorisé sur la seule branche `main`. Pas d’accès à Infomaniak, au catalogue ou au Store. La branche de diffusion `site-v1` avance uniquement après validation du lot et signature ; son sommet porte le manifeste, son parent les fichiers.
- Au chargement et environ toutes les dix minutes pendant la consultation, le navigateur contrôle la signature avec la clé publique installée sur mathmart.ch. Le service worker traite uniquement les URL exactes du lot. Les fichiers sont vérifiés avant bascule du cache, puis à la lecture. Il refuse les retours à une génération antérieure tant que le cache est présent. « Contenu vérifié » renvoie au code source correspondant. Si la page est déjà utilisée, le changement attend la prochaine navigation.
- Sans JavaScript, sans service worker ou sans stockage : la copie Infomaniak reste utilisable. Si GitHub est indisponible, la dernière copie vérifiée peut encore être affichée. Ce n’est pas un mode hors connexion intégral. Le logo, les scripts et la clé sont toujours locaux. Le ZIP de secours, les moteurs sans JavaScript et les aperçus sociaux ne changent pas automatiquement.
- Vérification publique : `node tools/site_probe.mjs` (Node 22+). Contrôler aussi les deux accueils, le thème, les liens Setup/ZIP, le support et les deux notices. En cas d’erreur de contenu, corriger ou annuler la modification sur `main`, attendre la CI et publier une **nouvelle** génération, sans réécrire la branche de diffusion.

### Installation initiale et mise à jour des scripts ou de la clé

1. Sur une stable : `python3 -m unittest discover -s tools`, `node --test tools/test_site_release.mjs tools/test_site_channel.mjs` puis `python3 tools/site_build.py --bootstrap` (Python 3.11+). Prévisualiser uniquement `dist/site`. Le site ne partage pas de code avec le dashboard historique dans `web/`.
2. Sauvegarder la copie en ligne. Sur mathmart.ch seulement, transférer par le Web FTP HTTPS du Manager le ZIP `dist/Sentinel-mathmart.ch-amorce-v1.zip` (20 fichiers, dont l’accueil racine et `sentinel-sw.js`). Vérifier les noms, décompresser à la racine, comparer les fichiers en HTTPS, puis retirer le ZIP du serveur. Ne jamais envoyer tout `dist/`, les sources ou un secret. Sans `--bootstrap`, seul le sous-dossier `sentinel/` est archivé.
3. Les changements de protocole, de scripts, de chemins ou de clé nécessitent une nouvelle installation de cette amorce compatible. Prévoir un canal distinct pour une rotation de clé et tester la migration avant retrait de l’ancien. Conserver une copie locale de secours à jour lors de ces opérations.

## Contrôle après publication

Le [workflow du canal](../.github/workflows/release-channel.yml) s’exécute pour une publication stable (`release.published`) ou manuellement sur `main`. Il ne modifie ni le dépôt ni la release.

- Le contrôle Linux interroge le même point d’accès public que l’application. Il attend brièvement la propagation du tag attendu, vérifie les téléchargements, leurs empreintes, le contenu exact du ZIP et la provenance GitHub des deux artefacts pour le commit du tag et le workflow Windows sur `main`.
- Une VM Windows utilise ensuite le code client de la même révision de `main` que le contrôle Linux, vérifie la détection depuis les versions 5.6 à 6.5.0 et les préversions 5.8, 6.4, 6.5 et 6.6, puis l’absence de proposition sur la version courante, télécharge le Setup dans un dossier temporaire et vérifie son marquage et son intégrité. **Elle ne l’exécute pas.** La validation antérieure à la publication reste nécessaire pour l’installation et la relance.
- Ce contrôle vient **après** la publication. En cas d’échec, examiner les résultats, vérifier le tag et les artefacts et corriger la diffusion. Ne pas présenter un échec réseau comme une validation. Si besoin, republier sous une version supérieure après validation.
- Si une future automatisation publie par `GITHUB_TOKEN`, [GitHub peut ne pas déclencher un second workflow](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow). Déclencher explicitement le contrôle depuis `main` et vérifier son résultat. Ne pas partager le secret du catalogue avec cette tâche.

### Relancer sans publier

Exemple pour la 6.5.0 après publication. Omettre le paramètre de tag du workflow pour vérifier la stable en cours.

```sh
gh workflow run release-channel.yml --ref main -f expected_tag=v6.5.0
```

Localement, avec Python 3.11+ et GitHub CLI récent authentifié pour les attestations :

```sh
python3 -m unittest discover -s installer -p 'test_release_channel.py'
python3 installer/release_channel.py --expected-tag v6.5.0
```

Le script ne lance pas l’installateur. Il utilise un répertoire temporaire pour les vérifications avec `gh attestation verify`. Ne pas ajouter les téléchargements au dépôt.
