# Sécurité

Plume 0.3.2 est une préversion non signée. Sauvegarde tes données avant de tester une désinstallation. Privilégie un environnement isolé et un compte standard. Vérifie la commande du désinstalleur avant de l’autoriser.

## Signaler un problème sensible

Utilise le signalement privé de GitHub dans **Security → Report a vulnerability** si ce bouton est disponible. À défaut, ouvre une demande de contact sans publier de détail technique sensible. N’envoie jamais de journal brut, de fichier de registre, de manifeste de quarantaine ou de capture contenant des chemins personnels.

Indique la version de Plume, la version de Windows, la portée du compte et les étapes minimales pour reproduire le problème avec des données fictives. Si une opération a déplacé des fichiers inattendus, conserve leur quarantaine et son manifeste. Ne poursuis pas le nettoyage.

## Limites de la quarantaine

La quarantaine conserve les éléments sur le même disque. Elle ne protège pas contre une panne de disque ou les modifications effectuées par un autre programme. Le contrôle de taille et de métadonnées des dossiers ne constitue pas un contrôle cryptographique. La comparaison SHA-256 cible les copies temporaires admissibles du désinstalleur.

[Guide de restauration](docs/guide.md)
