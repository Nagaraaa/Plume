# Sécurité

L’exécutable de Plume 0.12.6 ne porte pas de signature Windows Authenticode. Pour le premier téléchargement, utilise la [publication officielle](https://github.com/Nagaraaa/Plume/releases/tag/v0.12.6). Sauvegarde tes données avant de tester une désinstallation. Privilégie un environnement isolé et un compte standard. Vérifie la commande du désinstalleur avant de l’autoriser.

Les confirmations des actions sensibles suivent le thème de Plume. **Annuler** est le choix par défaut. Appuie sur **Échap** ou ferme la fenêtre pour annuler. En mode contraste élevé ou si la confirmation de Plume ne peut pas s’afficher, Plume utilise une boîte de dialogue Windows. Les demandes d’élévation de privilèges (UAC) restent distinctes.

## Signaler un problème sensible

Utilise le signalement privé de GitHub dans **Security → Report a vulnerability** si ce bouton est disponible. À défaut, ouvre une demande de contact sans publier de détail technique sensible. N’envoie jamais de journal brut, de fichier de registre, de manifeste de quarantaine ou de capture contenant des chemins personnels.

Indique la version de Plume, la version de Windows, la portée du compte et les étapes minimales pour reproduire le problème avec des données fictives. Si une opération a déplacé des fichiers inattendus, conserve leur quarantaine et son manifeste. Ne poursuis pas le nettoyage.

## Mises à jour portables

Le module de mise à jour accède au réseau quand tu demandes une vérification ou une installation. **Vérifier au démarrage** est désactivé par défaut. Les requêtes HTTPS passent par WinHTTP vers GitHub et ses serveurs de téléchargement. Plume ne transmet pas l’inventaire des applications.

Plume vérifie localement la signature ECDSA P-256 du champ `payload` décodé de `plume-update.json`. Il utilise SHA-256, la clé publique intégrée à Plume et les fonctions cryptographiques de Windows (CNG). La signature couvre la version, les notes dans les deux langues, la taille et l’empreinte SHA-256 de `Plume.exe`. Elle ne couvre pas le ZIP. Ce contrôle suppose que tu fais déjà confiance à la copie de Plume utilisée pour la mise à jour.

Après confirmation, Plume vérifie à nouveau l’offre puis compare la taille et l’empreinte du fichier reçu aux valeurs attendues. Il refuse le remplacement en mode administrateur, pendant un suivi actif ou dans un dossier redirigé. La version précédente reste dans le même dossier.

## Suivi et rapports

Le suivi compare les métadonnées de deux relevés locaux. Il ne copie ni le contenu des fichiers ni les données des valeurs de registre. Les chemins des rapports exportés peuvent révéler ton nom de compte et les logiciels installés.

La présence d’un chemin ne prouve ni l’identité du fichier ni son appartenance à une application. Le rapport ne permet aucune mise en quarantaine. Pour une nouvelle inscription reconnue, les chemins déjà observés avant l’installation bénéficient d’une protection supplémentaire pendant l’analyse des résidus. Cette protection dépend du dernier rapport en mémoire et ne survit pas à la fermeture de Plume.

## Vérifier un retrait

Si Windows répertorie encore l’application, Plume vérifie automatiquement le retrait tant que le choix de recherche reste ouvert. Le contrôle porte sur la dernière tentative et expire après 30 minutes au maximum. **Vérifier à nouveau** lance le même contrôle sans relancer le désinstalleur.

Une nouvelle désinstallation ou la fermeture de Plume invalide la vérification en attente. Les références des retraits confirmés restent en mémoire jusqu’à la fermeture de Plume. Une demande de redémarrage ne donne pas de référence réutilisable.

Le journal seul ne confirme aucun retrait et ne rétablit aucune autorisation. Dans **Résidus → Retraits à vérifier**, **Examiner** reste en lecture seule. Si l’entrée a disparu, **Analyser** peut proposer une recherche par nom. La recherche par nom seul reste en lecture seule, même si une commande demande le retrait manuel. La sélection explicite d’un dossier de programme ne donne aucun droit sur les autres dossiers du même nom.

L’action d’une ligne soumet uniquement son identifiant au contrôle et à la confirmation habituels. Les autres cases cochées ne sont pas incluses. Dans les résultats détaillés, une sélection partiellement masquée par un filtre bloque les actions groupées. **Afficher tout** permet de revoir les éléments cochés.

## Dossiers temporaires

Après un retrait individuel ou un retrait de lot confirmé dans la session, la recherche approfondie peut vérifier directement un sous-dossier de Temp. Le nom complet du produit doit correspondre au dernier segment de son dossier d’installation. La comparaison ordinale de Windows ignore les différences de casse et conserve les accents. Une erreur de comparaison bloque le signalement. Un nom générique, une collision identifiée ou un chemin redirigé bloque ce signalement. Ce résultat reste en lecture seule. La détection des copies de désinstalleur par empreinte et le nettoyage manuel de fichiers temporaires ont leurs propres contrôles.

## Résidus à vérifier

Après un retrait individuel confirmé sans redémarrage, le scan exige une référence valide et un clic sur **Scanner**. **Tout sélectionner** est limité aux résultats vérifiés, complets et non exclus. Le groupe peut inclure un dossier au nom exact sous LocalAppData, une clé utilisateur admissible ou une copie temporaire vérifiée du désinstalleur. Les profils Roaming nécessitent une action individuelle. Un dossier peut contenir des données personnelles. Lis les chemins avant de valider.

Les éléments conservés sont exclus de la sélection, y compris au clavier. Une autre édition encore inscrite peut partager un dossier ou une clé utilisateur. Plume utilise le nom complet et certaines variantes de version uniquement pour bloquer un retrait en cas de doute. Il vérifie de nouveau le partage après confirmation.

Une clé HKLM ne peut être retirée que sur choix individuel, pour une application EXE vérifiée avant et après désinstallation. Seule une clé 64 bits sans enfant de la forme `HKLM\Software\Éditeur\Produit` peut être proposée. Plume vérifie l’identité du produit, les installations concurrentes, les valeurs et les droits. Le renommage conserve l’original sur place. La récupération exige la clé sauvegardée et sa fiche locale. Il n’existe aucune copie hors du registre.

Si les droits courants ne suffisent pas, un processus distinct demande l’autorisation Windows pour un seul renommage. Il vérifie le processus demandeur, son compte, sa session et la clé ouverte. Il demande une confirmation du chemin réel avant le changement. Les droits ne remplacent aucun contrôle d’attribution. Une personne qui modifie à la fois le programme, ses données ou le registre avec des privilèges suffisants reste hors du modèle de protection.

Un raccourci ne devient sélectionnable qu’avec une preuve en mémoire prise avant la désinstallation d’un programme EXE. Plume compare les informations du raccourci à l’exécutable déclaré, dans un répertoire dédié. Une cible encore présente, une autre installation concernée ou un raccourci modifié bloque le retrait. Le déplacement et la restauration contrôlent les octets liés au chemin d’origine et utilisent le même fichier ouvert sans écrasement. Cette empreinte ne protège pas contre un tiers capable de réécrire à la fois le fichier et sa fiche.

**Retirer avec Windows** conserve le mécanisme de Corbeille et d’élévation de Windows. Plume ne s’élève pas lui-même. Si l’opération est interrompue, Plume signale comme conservés les dossiers dont l’empreinte est inchangée. Un changement inattendu reste une erreur. Aucune nouvelle tentative n’est lancée automatiquement.

Une recherche par nom, un aperçu ou le journal ne permettent jamais de déverrouiller ces éléments. Il faut une désinstallation confirmée dans cette session. Plume vérifie de nouveau le reçu, les inscriptions, les dossiers partagés et les empreintes après la confirmation. Le contrôle des fichiers et le déplacement restent deux opérations distinctes.

- Pour une installation machine admissible, le dossier déclaré doit être un enfant direct de Program Files, porter exactement le nom distinctif du produit et ne contenir que des répertoires vides.
- Pour Options+, les exceptions sont limitées aux emplacements du produit, aux journaux reconnus et aux copies temporaires dont les trois fichiers concordent par SHA-256 avec ceux de l’installation vérifiée. Le dossier parent de l’éditeur est exclu.
- Pour le cache de l’installeur Options+ 3.0.1033036, le nom doit contenir un GUID et le suffixe exact du produit. Le retrait exige les neuf fichiers attendus et les neuf empreintes SHA-256 des ressources d’origine. Un cache inaccessible ou différent reste en lecture seule. Plume ne s’élève pas pour l’inspecter.
- Windows reçoit les dossiers cochés dans une opération de mise à la Corbeille. Il gère les demandes d’accès. Plume ne modifie aucune permission et ne retente pas une suppression définitive. Annule si Windows propose une suppression définitive.
- La clé utilisateur Options+ peut comprendre son seul enfant Data. Plume vérifie une empreinte des noms, types et valeurs, puis renomme la clé dans son parent. La restauration refuse une destination occupée ou un contenu modifié.

## Accès système et liens externes

Pour l’installation reconnue de **Logi Options+**, Plume vérifie l’inscription Windows, l’éditeur, le chemin dans Program Files et la commande exacte. Plume contrôle la signature du désinstalleur et le nom du signataire, `Logitech Inc`, avec les données disponibles localement. Plume demande ensuite à Windows d’exécuter cet outil avec les droits administrateur. Si un contrôle échoue, Plume bloque ce lancement.

La recherche approfondie consulte les services, pilotes et tâches planifiées en lecture seule. Si nécessaire, Plume interroge le Planificateur de tâches local via l’interface COM de Windows. Le rapport indique le nombre de correspondances par source sans exposer les arguments des commandes.

Les notes de désinstallation reposent sur les informations déclarées par les programmes. Elles ne garantissent pas l’identité de l’éditeur. Les boutons de guide ouvrent des adresses HTTPS prédéfinies uniquement sur demande. Les protections des dossiers McAfee et Autodesk reconnus concernent les actions de Plume. Elles ne limitent pas les désinstalleurs tiers.

## Limites de la quarantaine

La quarantaine conserve les éléments sur le même disque. Elle ne protège pas contre une panne de disque ou les modifications effectuées par un autre programme.

La vérification SHA-256 couvre les copies temporaires admissibles du désinstalleur et, depuis la 0.4.0, les dossiers **Programme local** mis de côté. Pour ces dossiers, elle inclut les chemins relatifs, les types, les tailles et les contenus des flux principaux. Les autres dossiers sont contrôlés par leurs métadonnées. Les permissions et les flux NTFS alternatifs restent hors empreinte. Les manifestes sont locaux et non signés. La vérification et le déplacement sont deux opérations distinctes.

[Guide de restauration](docs/guide.md)
