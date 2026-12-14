# Sécurité

L’exécutable de Plume 0.9.2 ne porte pas de signature Windows Authenticode. Pour le premier téléchargement, utilise la [publication officielle](https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2). Sauvegarde tes données avant de tester une désinstallation. Privilégie un environnement isolé et un compte standard. Vérifie la commande du désinstalleur avant de l’autoriser.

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

## Accès système et liens externes

Si Windows répertorie encore l’application, les deux recherches proposées sont en lecture seule. **Vérifier à nouveau** concerne uniquement la dernière tentative, pendant cinq minutes au maximum. Plume vérifie le retrait sans relancer le désinstalleur. Une nouvelle tentative de désinstallation ou la fermeture de Plume met fin à ce délai.

Les références de retrait confirmé restent en mémoire jusqu’à la fermeture de Plume. Une demande de redémarrage ne donne pas de référence réutilisable. Le journal seul ne confirme aucun retrait et ne rétablit aucune autorisation. Après avoir relancé Plume, tu peux rechercher par nom un retrait confirmé ou examiner une désinstallation non confirmée en lecture seule. Vérifie les chemins, surtout si tu as réinstallé l’application.

La recherche approfondie consulte les services, pilotes et tâches planifiées en lecture seule. Si nécessaire, Plume interroge le Planificateur de tâches local via l’interface COM de Windows. Le rapport indique le nombre de correspondances par source sans exposer les arguments des commandes.

Les notes de désinstallation reposent sur les informations déclarées par les programmes. Elles ne garantissent pas l’identité de l’éditeur. Les boutons de guide ouvrent des adresses HTTPS prédéfinies uniquement sur demande. Les protections des dossiers McAfee et Autodesk reconnus concernent les actions de Plume. Elles ne limitent pas les désinstalleurs tiers.

## Limites de la quarantaine

La quarantaine conserve les éléments sur le même disque. Elle ne protège pas contre une panne de disque ou les modifications effectuées par un autre programme.

La vérification SHA-256 couvre les copies temporaires admissibles du désinstalleur et, depuis la 0.4.0, les dossiers **Programme local** mis de côté. Pour ces dossiers, elle inclut les chemins relatifs, les types, les tailles et les contenus des flux principaux. Les autres dossiers sont contrôlés par leurs métadonnées. Les permissions et les flux NTFS alternatifs restent hors empreinte. Les manifestes sont locaux et non signés. La vérification et le déplacement sont deux opérations distinctes.

[Guide de restauration](docs/guide.md)
