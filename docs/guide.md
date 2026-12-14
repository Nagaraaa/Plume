# Utiliser Plume

Plume fonctionne sans installation. Utilise une seule instance à la fois sur un compte Windows standard. Les différents exemplaires partagent le même journal et la même quarantaine.

## Trouver une application

| Raccourci | Action |
| --- | --- |
| <kbd>Ctrl</kbd> + <kbd>F</kbd> | Rechercher par nom ou éditeur, avec ou sans accents |
| <kbd>↑</kbd> <kbd>↓</kbd> | Naviguer entre les lignes de la liste |
| <kbd>Entrée</kbd> | Ouvrir ou fermer la fiche |
| <kbd>Espace</kbd> | Cocher ou décocher l’application admissible |
| <kbd>Maj</kbd> + clic | Étendre la sélection ou la désélection à une plage de lignes, en ignorant les applications protégées |
| <kbd>Maj</kbd> + <kbd>F10</kbd> | Ouvrir le menu de la ligne. Utiliser les flèches et <kbd>Échap</kbd> pour en sortir |
| <kbd>Ctrl</kbd> + <kbd>A</kbd> | Sélectionner les applications désinstallables du filtre en cours |
| <kbd>F5</kbd> | Actualiser l’inventaire ou relancer l’analyse affichée |
| <kbd>Échap</kbd> | Interrompre une analyse en cours ou quitter les résultats |

La loupe permet de chercher dans un champ précis. **Détails techniques** affiche le domaine du site et le commentaire de l’éditeur lorsqu’ils sont disponibles. Plume ne contacte pas ce site.

Le bouton **Identifier** accepte un fichier EXE ou une fenêtre. Un programme portable peut être absent de l’inventaire. Dans **Filtrer par état**, choisis **Dossier partagé** pour repérer les logiciels qui déclarent le même emplacement.

Quand plusieurs logiciels partagent un dossier, vérifie les noms dans la fiche avant de désinstaller. Un assistant tiers peut toucher des fichiers communs. Plume bloque la mise en quarantaine des résidus ambigus. Le masquage d’une entrée orpheline admissible reste une opération distincte.

**Mesurer** additionne les tailles des fichiers du dossier déclaré. Une différence avec la taille annoncée par l’éditeur peut provenir de données partagées, de la compression ou d’une information obsolète.

## Désinstaller et contrôler le résultat

1. Sauvegarde les données à conserver et ferme les applications concernées. Pour tes premiers essais, privilégie un système de test.
2. Choisis **Désinstaller**. Si tu demandes un point de restauration et que Plume ne peut pas le vérifier, le lot s’arrête avant la première application.
3. Vérifie le produit et la commande affichés dans la confirmation Windows. L’assistant de l’éditeur peut demander des droits supplémentaires, supprimer les préférences ou redémarrer Windows.
4. Plume vérifie deux fois que l’entrée a disparu. Certains assistants passent la main à un autre processus. Si un dossier est encore en cours de suppression, attends la fin de l’assistant, puis appuie sur **F5**.
5. Examine les résultats et change de mode si nécessaire. Une réinstallation détectée invalide l’analyse précédente. Ouvre la nouvelle fiche pour recommencer. Une référence dans « Ouvrir avec » peut être ancienne.

**Arrêter après celle-ci** laisse finir l’assistant déjà lancé. Un refus, une erreur, une demande de redémarrage ou une entrée toujours présente interrompt la file.

Pour Riot Vanguard, VALORANT et League of Legends, la confirmation tient compte des jeux détectés que tu conserves. **Guide Riot** ouvre [l’aide officielle](https://support.riotgames.com/fr-fr/riot/performance/uninstall-and-disable-vanguard) dans ton navigateur, uniquement sur demande.

## Retrait manuel

Depuis **Nettoyage**, cherche un nom précis ou choisis un dossier ou un fichier EXE. Le chemin sélectionné apparaît sous le champ. En modifiant le nom, tu repasses à une recherche par nom. Une correspondance de nom peut désigner des documents ou une autre application.

Avec un EXE, Plume examine son dossier parent. Seuls les dossiers de programme admissibles directement sous `%LOCALAPPDATA%\Programs` peuvent être déplacés en retrait manuel. Les autres emplacements choisis sont consultatifs. Le filtre **Déplaçables** apparaît si la liste mélange les deux types de résultats.

La recherche approfondie lit les cibles locales des raccourcis du Bureau et du menu Démarrer sans les ouvrir. Une abréviation du nom du programme peut être reconnue si le dossier et l’EXE déclaré concordent. Les références du registre et les raccourcis ainsi identifiés restent en lecture seule.

Plume vérifie aussi certaines paires éditeur/produit et les noms de valeurs de compatibilité Windows. La recherche de compatibilité examine jusqu’à 512 noms par clé et ignore les chemins trop longs. Le rapport affiche la clé et le nombre de correspondances. Ces références peuvent subsister après un retrait réussi.

Dans la fiche d’une application protégée, les fichiers restent en lecture seule. Si un désinstalleur EXE du compte courant est introuvable et que l’enregistrement est admissible, **Examiner l’entrée orpheline** permet de vérifier l’entrée avant de la masquer. La quarantaine permet de la rétablir. Masquer une entrée ne désinstalle pas son programme.

## Mettre de côté et restaurer

- Dans **Réglages**, ajoute les chemins à protéger. Les exclusions s’appliquent aux sélections de Plume, y compris les parents et sous-dossiers concernés. Elles ne s’appliquent pas aux assistants tiers.
- Vérifie les chemins, coche les éléments et choisis **Mettre en quarantaine**. Plume déplace les fichiers sur le même lecteur. L’espace reste occupé. Les clés utilisateur admissibles sont renommées et les entrées orphelines sont masquées.
- Dans **Quarantaine**, coche les éléments puis choisis **Restaurer**. Le dossier parent doit exister et la destination doit être libre. Si elle a été recréée, conserve séparément les deux versions. Si un dossier de programme a changé en quarantaine, Plume bloque son retour. Garde son contenu et son manifeste pour inspection.
- Pour un dossier **Programme local**, Plume vérifie aussi le contenu des fichiers par SHA-256. La limite est de 512 Mio, 8 192 entrées et 64 niveaux. Une ancienne quarantaine sans empreinte reste restaurable après avertissement. Son envoi à la Corbeille est bloqué.
- **Corbeille** s’applique aux fichiers et dossiers. Elle retire aussi leur manifeste de Plume. Si Windows propose une suppression définitive, annule pour préserver les données. Pour revenir depuis la Corbeille Windows, restaure le dossier entier, puis rouvre la quarantaine.

## Nettoyage et données locales

Les fichiers temporaires sont filtrés au premier niveau par extension, par ancienneté et par date de dernier accès. Windows peut fournir des dates incomplètes. Ferme les navigateurs avant de déplacer leurs caches. Les listes de documents récents ciblent les raccourcis locaux `.lnk`.

Le journal et la quarantaine se trouvent dans `%LOCALAPPDATA%\Plume-Data`. Les préférences et exclusions sont dans le profil WebView2. Les entrées de démarrage suspendues sont sous `HKCU\Software\Plume\Suspended`. Avant de cesser d’utiliser Plume, restaure les éléments et les démarrages à conserver.

Les rapports CSV, texte et HTML peuvent révéler les programmes installés et des chemins personnels. Garde les rapports et sauvegardes `.reg` en lieu sûr.

[Retour à l’accueil](../README.md)
