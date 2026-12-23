# Applications · Sentinel 6.0

**Applications** répond à « qu’est-ce qui est installé ? ». **Mises à jour** répond à « quelle nouvelle version peut-on installer ? ». Les deux compteurs n’ont pas à coïncider.

## Retrouver un logiciel

1. Ouvrez **Applications**. La lecture se déroule en arrière-plan ; **Actualiser** relit les sources. Vous pouvez changer de page ou réduire la fenêtre.
2. Recherchez un nom, une version, un éditeur, une architecture ou un identifiant. **Bureau** affiche les logiciels du compte et de la machine. **Store / MSIX** couvre les paquets principaux du compte (ils ne proviennent pas forcément du Store). **WinGet** comprend les correspondances et les entrées non rapprochées. Ces filtres peuvent donc se recouper.
3. **Détails** montre l’emplacement déclaré si disponible, la provenance, la portée et les limites de l’action. Une « vue x86 » ou « vue x64 » est la vue d’enregistrement de Windows, pas une analyse du binaire. Les entrées des deux vues machine et du compte restent distinctes.
4. Si Windows indique une taille, celle-ci est **estimée**. **Taille décroissante** classe les éléments selon la dernière taille disponible et place les inconnues en dernier. **Mesurer le dossier** lit au plus 100 000 entrées d’un dossier d’application local compatible sous Program Files, avec le moteur de Stockage. La mesure peut inclure des éléments partagés ou manquer des fichiers ailleurs sur le disque. Elle ne prédit pas le gain d’une désinstallation. Un dossier absent, système, lié ou inaccessible peut rester non mesuré.

WinGet n’est rattaché à une fiche que pour un nom et une version sans ambiguïté. Un **(?)** indique une version ou un rapprochement incertain. Une fiche séparée n’est donc pas nécessairement une autre copie du logiciel. Si une source est indisponible, Sentinel l’indique et conserve les autres résultats. L’inventaire n’accepte pas les accords du Store et n’installe pas de mise à jour.

## Application portable

**Ajouter un portable** ouvre le sélecteur d’un fichier local `.exe`. Sentinel lit sa taille, sa version exploitable et, si elle est vérifiable, l’organisation signataire. Il n’exécute pas le fichier. Les portables sont ajoutés pour la session en cours, jusqu’à 100 chemins. **Retirer de la liste uniquement** ne touche pas au disque.

## Réparer ou désinstaller

1. Enregistrez votre travail, sauvegardez les données du logiciel et fermez-le. Une session administrateur du **même compte** est requise.
2. Filtrez sur **Modifiables**. Cochez de 1 à 20 produits. Aucun n’est présélectionné. La sélection est conservée entre filtres et pages. **Ma sélection** limite la vue aux éléments cochés qui satisfont les filtres actuels. L’aperçu inclut tous les produits cochés, même ceux d’une autre page.
3. Choisissez **Réparer…** ou **Désinstaller…**, puis vérifiez tous les noms, versions, emplacements et effets. L’opération doit être autorisée pour chacun des produits. Changer de page avant confirmation ferme l’aperçu. **Annuler** n’effectue aucune action.
4. Après **Confirmer**, les produits sont traités l’un après l’autre. **Arrêter après celle-ci** laisse finir l’opération engagée. Un redémarrage demandé interrompt le lot ; Sentinel ne redémarre pas le PC. Vérifiez le bilan produit par produit et l’inventaire relu. Si une source ou une interaction est requise, utilisez la procédure officielle de l’éditeur.
5. Les **dossiers encore présents** après retrait sont des indices, pas des déchets confirmés. Ils peuvent être partagés ou contenir vos données ; Sentinel ne les supprime pas.

Seuls certains produits **Windows Installer (MSI) installés pour la machine** sont modifiables. L’identifiant, le contexte, le paquet, l’éditeur, le nom, la version, les restrictions et le dossier doivent être vérifiables. Les paquets MSIX, portables, applications du compte et installateurs non confirmés restent en lecture seule. Des filtres conservateurs écartent notamment des composants Windows, pilotes, outils de protection et bibliothèques partagées. L’absence de coche ne signifie pas que le logiciel est défectueux.

Le processus administrateur résout à nouveau la fiche et refuse les données modifiées. Il ne lance pas les chaînes du registre. Il vérifie les processus détectables du dossier et interroge le gestionnaire de redémarrage pour un échantillon de fichiers exécutables locaux (au plus 256 dans les 4 096 premières entrées). Ces contrôles ne détectent pas tous les verrouillages. Le produit MSI gère ses propres actions : une réparation peut réinitialiser des préférences et un retrait pour tous les comptes peut supprimer des données. Il ne s’agit pas d’une opération réversible.

## Retrouver un résultat

Le dernier lot reste visible dans **Applications**. Dans **Historique**, retrouvez les réparations et désinstallations avec leur résultat par produit. Comme les autres bilans, ces rapports locaux peuvent mentionner des noms de logiciels ; ne les publiez pas bruts. Les chemins des dossiers restants ne sont pas ajoutés au bilan. Le ZIP de diagnostic ne reprend ni cette liste de produits, ni les chemins, ni les commandes.
