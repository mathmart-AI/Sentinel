# Contribuer à Sentinel

1. Vérifier la [feuille de route](ROADMAP.md) et les tickets ouverts. Discuter des changements de comportement avant d’ajouter une fonction sensible.
2. Partir de `main` sur une branche dédiée. Cibler `main` en pull request. Ne pas modifier le catalogue publié sur `catalog-v1` à la main. La distribution de référence passe par [les releases](https://github.com/mathmart-AI/Sentinel/releases), pas par les archives du code.
3. Séparer logique testable (`src/`) et opérations Windows (`src/windows/`). Utiliser des données fictives. Conserver la navigation pendant les analyses, les confirmations explicites et la restauration des réglages.
4. Mettre à jour la documentation et indiquer les tests effectués, ceux non exécutés et les limites matérielles. Ne pas versionner `target/`, `dist/`, les rapports, les secrets ou les configurations personnelles.

## Contrôles de base

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 -m unittest discover -s catalog
node catalog/test_sign.mjs
python3 -m unittest discover -s installer -p 'test_release_channel.py'
python3 -m unittest discover -s tools
```

Hors Windows, compiler aussi pour Windows x64 selon le [README](README.md). Ne jamais exécuter de maintenance réelle sur le poste de développement. Les essais des fournisseurs, de l’installateur et de mise à niveau sont réservés aux [environnements de validation](docs/validation-windows.md). Voir [AGENTS.md](AGENTS.md) pour les tests v4 et le format UTF-8 BOM / CRLF des scripts PowerShell.

Les workflows doivent déclarer les permissions minimales et référencer chaque action par un SHA complet. Ni publication ni secret de signature dans les tests de pull requests. Aucun paquet provenant d’une contribution externe ne doit être publié automatiquement.

Pour une faille potentielle, [signaler en privé](SECURITY.md) au lieu d’ouvrir une pull request publique.
