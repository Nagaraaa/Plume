# Sécurité

Plume 0.6.0 est une préversion non signée. Sauvegarde tes données avant de tester une désinstallation. Privilégie un environnement isolé et un compte standard. Vérifie la commande du désinstalleur avant de l’autoriser.

## Signaler un problème sensible

Utilise le signalement privé de GitHub dans **Security → Report a vulnerability** si ce bouton est disponible. À défaut, ouvre une demande de contact sans publier de détail technique sensible. N’envoie jamais de journal brut, de fichier de registre, de manifeste de quarantaine ou de capture contenant des chemins personnels.

Indique la version de Plume, la version de Windows, la portée du compte et les étapes minimales pour reproduire le problème avec des données fictives. Si une opération a déplacé des fichiers inattendus, conserve leur quarantaine et son manifeste. Ne poursuis pas le nettoyage.

## Suivi et rapports

Le suivi compare les métadonnées de deux relevés locaux. Il ne copie ni le contenu des fichiers ni les données des valeurs de registre. Les chemins des rapports exportés peuvent révéler ton nom de compte et les logiciels installés.

La présence d’un chemin ne prouve ni l’identité du fichier ni son appartenance à une application. Le rapport ne permet aucune mise en quarantaine. Pour une nouvelle inscription reconnue, les chemins déjà observés avant l’installation bénéficient d’une protection supplémentaire pendant l’analyse des résidus. Cette protection dépend du dernier rapport en mémoire et ne survit pas à la fermeture de Plume.

## Accès système et liens externes

La recherche approfondie consulte les services, pilotes et tâches planifiées en lecture seule. Si nécessaire, Plume interroge le Planificateur de tâches local via l’interface COM de Windows. Le rapport indique le nombre de correspondances par source sans exposer les arguments des commandes.

Les notes de désinstallation reposent sur les informations déclarées par les programmes. Elles ne garantissent pas l’identité de l’éditeur. Les boutons de guide ouvrent des adresses HTTPS prédéfinies uniquement sur demande. Les protections des dossiers McAfee et Autodesk reconnus concernent les actions de Plume. Elles ne limitent pas les désinstalleurs tiers.

## Limites de la quarantaine

La quarantaine conserve les éléments sur le même disque. Elle ne protège pas contre une panne de disque ou les modifications effectuées par un autre programme.

La vérification SHA-256 couvre les copies temporaires admissibles du désinstalleur et, depuis la 0.4.0, les dossiers **Programme local** mis de côté. Pour ces dossiers, elle inclut les chemins relatifs, les types, les tailles et les contenus des flux principaux. Les autres dossiers sont contrôlés par leurs métadonnées. Les permissions et les flux NTFS alternatifs restent hors empreinte. Les manifestes sont locaux et non signés. La vérification et le déplacement sont deux opérations distinctes.

[Guide de restauration](docs/guide.md)
