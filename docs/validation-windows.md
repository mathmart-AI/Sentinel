# Validation de Sentinel v5 sur Windows

Cette procédure sépare les essais de lecture des opérations qui modifient un vrai PC. Une compilation croisée ne valide ni une session Windows ni le catalogue de pilotes de votre machine.

## Vérification rapide sans modifier les réglages

1. Sur un PC Windows 10 ou 11 x64 de test, vérifiez l’empreinte de l’installateur comme indiqué dans le [guide](../README.md). Ne désactivez pas SmartScreen ni l’antivirus. Notez la version de Windows, la langue et le type de compte.
2. Installez Sentinel. Seul le programme d’installation doit demander des droits élevés à ce stade. Vérifiez le raccourci Bureau, le menu Démarrer, l’entrée dans Applications et les trois fichiers `Sentinel.exe`, `Licences.txt` et `Desinstaller.exe` dans le dossier `Sentinel Maintenance` de Program Files.
3. Lancez l’application normalement. Elle ne doit pas ouvrir une console, un navigateur, un serveur HTTP ou une demande UAC. Un second lancement doit signaler que la fenêtre existe déjà.
4. Cliquez sur **Lancer le bilan**. Comparez au moins la carte graphique, sa version, le stockage et la mémoire avec le Gestionnaire de périphériques et le Gestionnaire des tâches. Une valeur indisponible ne doit pas être présentée comme une réussite.
5. Ouvrez **Matériel**, filtrez par fabricant ou par version et testez **À vérifier**. Ouvrez **Profils**, changez d’onglet sans appliquer. Vérifiez qu’un portable ne se voit pas proposer le passage en haute performance par le profil Jeu.
6. Dans **Sécurité**, vérifiez les dates et le mode de Defender. Lancez la demande d’audit avancé, puis refusez l’UAC. Vérifiez le message d’annulation. Recommencez en autorisant uniquement cet audit en lecture seule. Les politiques d’entreprise ou une autre solution antivirus peuvent restreindre le résultat.
7. Dans **Mises à jour**, lancez une recherche en ligne. Comparez les résultats à Windows Update, y compris les mises à jour facultatives. Des écarts sont possibles selon la source et les politiques. Aucun paquet ne doit être coché au départ. Vérifiez la sélection, la confirmation et l’annulation sans installer.
8. Dans **Entretien**, lancez uniquement l’estimation. Testez les catégories et annulez la confirmation. Vérifiez l’historique et l’ouverture du dossier de rapports.

## Essais avec modifications, sur machine dédiée

Utilisez une sauvegarde indépendante et un compte de test. Pour une VM, créez un instantané au préalable. Un PC physique est préférable pour vérifier les pilotes, la batterie et les changements de plan d’alimentation. Ne lancez pas la v4 en parallèle.

- **Profils**. Notez le plan actuel et les quatre valeurs du profil (voir `src/windows/optimization.rs`). Appliquez Jeu, Jeu + capture, Autonomie, puis Restaurer. Vérifiez le retour exact au point de départ. Répétez en modifiant un réglage depuis Windows entre les essais. Aucun conflit ne doit être écrasé silencieusement.
- **Antivirus**. Avec Defender actif, lancez une analyse rapide. Comparez l’heure de fin et l’historique à Sécurité Windows. L’état inconnu, une erreur ou une analyse inachevée ne doivent pas être interprétés comme une absence de menaces. Aucune introduction de fichier malveillant n’est nécessaire.
- **Windows Update**. Vérifiez d’abord une seule mise à jour logicielle éligible. Pour un pilote, contrôlez la protection du système et vérifiez que le point récent est listé. Notez la version avant et après. Vérifiez les mises à jour différées en cas de redémarrage. Évitez les pilotes d’affichage ou de réseau sur une session distante.
- **Nettoyage**. Utilisez un compte jetable et des fichiers sans valeur. Vérifiez les catégories décochées, les fichiers de moins de sept jours, les fichiers modifiés après estimation et les fichiers verrouillés. Ne confirmez pas sur un compte contenant des données importantes.
- **Entretien**. Commencez par la vérification seule. Si une réparation est justifiée, comparez le résultat avec les journaux DISM et CBS. N’interrompez pas l’opération.
- **Désinstallation**. Restaurez le profil avant de retirer l’application. Testez le refus avec la fenêtre ouverte, la réinstallation par-dessus la même version, puis la désinstallation après fermeture. Vérifiez les raccourcis et les rapports conservés.

## Tests avec les sources sur Windows

Les tests classiques utilisent des données fictives et des dossiers temporaires. Les tests Windows supplémentaires vérifient la connexion locale entre processus et le refus d’un fichier non signé. Les tests `live_` sont désactivés par défaut. Ils lisent les fournisseurs du PC. Seul `live_catalog` demande une recherche en ligne. Aucun n’installe de pilote, ne lance d’analyse, ne modifie les profils ni ne crée de point de restauration.

```powershell
cargo test --locked
cargo test --locked live_overview -- --ignored --nocapture
cargo test --locked live_profiles -- --ignored --nocapture
cargo test --locked live_catalog -- --ignored --nocapture
cargo test --locked live_defender -- --ignored --nocapture
```

Le dernier contrôle suppose un Defender actif, lisible par le compte utilisé. Pour un signalement, relevez l’action, l’heure, le code Windows et le titre du contrôle. Relisez et expurgez les rapports avant de les transmettre.

## Dépendances et livraison

Audit du 22 décembre 2026 avec `cargo audit` sur le fichier verrouillé, cible x86_64 Windows. Vérifiez à nouveau les avis avant toute diffusion. L’audit signale trois avertissements pour cette résolution.

- [RUSTSEC-2026-0206](https://rustsec.org/advisories/RUSTSEC-2026-0206.html) et [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html) concernent `rustybuzz` et `ttf-parser`, dépendances indirectes non maintenues du rendu graphique. Les SVG utilisés sont intégrés dans le binaire. Surveillez les futures mises à jour d’iced, des bibliothèques de polices et de resvg.
- [RUSTSEC-2026-0253](https://rustsec.org/advisories/RUSTSEC-2026-0253.html) concerne `lru` 0.16.4. Présent dans le verrou via le moteur de rendu WGPU optionnel, il n’apparaît pas dans l’arbre compilé pour la cible Windows GNU. Le rendu logiciel tiny-skia est utilisé. Réévaluez cet avis en cas de changement de fonctionnalités.

```sh
cargo audit --target-os windows --target-arch x86_64
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i lru
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i rustybuzz
cargo tree --locked --target x86_64-pc-windows-gnu --edges normal -i ttf-parser
```

La commande de fabrication en mode `--verify` vérifie les en-têtes PE, les niveaux d’exécution des manifestes et compare l’exécutable et les notices extraits au contenu de la compilation. L’enveloppe NSIS est une application 32 bits qui exige une machine x64. Le programme qu’elle installe est en 64 bits. Ces contrôles ne prouvent pas la compatibilité des services Windows. Avant une diffusion publique, validez les parcours sur Windows, examinez les licences, signez l’application et l’installateur avec un certificat approprié et recalculez l’empreinte sur le fichier signé.
