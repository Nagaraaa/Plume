# Sécurité

Plume 0.4.0 est une préversion non signée. Sauvegarde tes données avant de tester une désinstallation. Privilégie un environnement isolé et un compte standard. Vérifie la commande du désinstalleur avant de l’autoriser.

## Signaler un problème sensible

Utilise le signalement privé de GitHub dans **Security → Report a vulnerability** si ce bouton est disponible. À défaut, ouvre une demande de contact sans publier de détail technique sensible. N’envoie jamais de journal brut, de fichier de registre, de manifeste de quarantaine ou de capture contenant des chemins personnels.

Indique la version de Plume, la version de Windows, la portée du compte et les étapes minimales pour reproduire le problème avec des données fictives. Si une opération a déplacé des fichiers inattendus, conserve leur quarantaine et son manifeste. Ne poursuis pas le nettoyage.

## Limites de la quarantaine

La quarantaine conserve les éléments sur le même disque. Elle ne protège pas contre une panne de disque ou les modifications effectuées par un autre programme.

La vérification SHA-256 couvre les copies temporaires admissibles du désinstalleur et, depuis la 0.4.0, les dossiers **Programme local** mis de côté. Pour ces dossiers, elle inclut les chemins relatifs, les types, les tailles et les contenus des flux principaux. Les autres dossiers sont contrôlés par leurs métadonnées. Les permissions et les flux NTFS alternatifs restent hors empreinte. Les manifestes sont locaux et non signés. La vérification et le déplacement sont deux opérations distinctes.

[Guide de restauration](docs/guide.md)
