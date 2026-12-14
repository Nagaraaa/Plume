# Utiliser Plume

Plume fonctionne sans installation. Utilise une seule instance à la fois sur un compte Windows standard. Les différents exemplaires partagent le même journal et la même quarantaine.

## Découvrir Plume

Le tutoriel s’ouvre automatiquement au premier lancement sur un profil vierge. Ses quatre étapes illustrées montrent comment désinstaller une application, choisir les résidus à mettre en quarantaine et les restaurer. Les exemples sont fictifs et le tutoriel ne modifie aucun fichier.

Clique sur **Passer** ou appuie sur **Échap** pour quitter le tutoriel. Pour le revoir, choisis **Tutoriel** dans **Réglages** ou **Quarantaine**.

## Choisir la langue

Dans **Réglages → Langue**, choisis **Français** ou **English**. Le changement est immédiat. Pour revenir au français, ouvre **Settings → Language → Français**.

Les profils existants restent en français. Au premier lancement sur un nouveau profil, Plume utilise le français si la langue du système commence par « fr », sinon l’anglais. Les désinstalleurs des éditeurs et les fenêtres de Windows gardent leurs propres réglages.

## Confirmer ou annuler une action

Pour les actions sensibles, Plume affiche une confirmation dans son thème clair ou sombre. **Annuler** est sélectionné par défaut. Tu peux aussi appuyer sur **Échap** ou fermer la fenêtre pour annuler l’action.

Plume utilise une boîte de dialogue Windows si le contraste élevé est activé ou si sa propre confirmation est indisponible. Les sélecteurs de fichiers, les demandes d’autorisation administrateur (UAC), les autres fenêtres de Windows et les désinstalleurs tiers gardent leur apparence.

## Mettre à jour Plume

**Tu utilises la 0.7.0 ou une version antérieure ?** Ferme Plume et [télécharge la 0.9.2 sur GitHub](https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2). Tu peux lancer `Plume.exe` seul ou extraire `Plume-v0.9.2-windows-x64.zip` dans un nouveau dossier pour obtenir aussi les guides. Plume lit lui-même le fichier `plume-update.json` lors des vérifications suivantes.

À partir de la 0.8.0, utilise **Réglages → Mises à jour**.

1. Clique sur **Vérifier maintenant**. Plume recherche une version plus récente sur GitHub, préversions comprises. L’option **Vérifier au démarrage**, désactivée par défaut, lance une vérification dès son activation puis à chaque démarrage.
2. Lis le résumé des nouveautés. Termine ou annule tout suivi en cours. Exporte le rapport si tu veux le conserver, car le redémarrage efface le rapport en mémoire.
3. Choisis **Installer et relancer** puis confirme dans la fenêtre de Plume. L’application vérifie le téléchargement, remplace son exécutable et redémarre. Tu retrouves alors les nouveautés en un à trois points. Les résumés précédents restent disponibles dans l’historique des versions.

Plume conserve tes réglages, ton journal et ta quarantaine. Il garde aussi l’ancien exécutable dans le même dossier sous le nom `Plume-<ancienne version>-<id>.previous`. Pour actualiser les guides, télécharge le nouveau ZIP.

Si l’installation est bloquée, vérifie que Plume fonctionne sans élévation de privilèges et que tu peux écrire dans son dossier. Utilise un disque local fixe et un chemin sans lien symbolique ni jonction. En cas d’erreur de signature ou d’intégrité, interromps la mise à jour et conserve la version actuelle.

Si la nouvelle version se ferme pendant les premières secondes, Plume tente de remettre l’ancienne en place. Si le problème survient plus tard, ferme Plume. Pour revenir à la version précédente, copie le fichier `.previous` créé pendant la mise à jour dans un nouveau dossier et renomme cette copie `Plume.exe`. En cas de doute sur l’origine de ce fichier, reprends la version voulue sur GitHub.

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

## Suivre une installation

1. Avant d’installer l’application, ouvre **Suivi** et clique sur **Démarrer le suivi**. Attends que Plume affiche **Installez l’application**.
2. Lance toi-même l’installateur. Garde Plume ouvert et évite d’installer ou de mettre à jour d’autres applications en même temps.
3. Une fois l’assistant terminé, clique sur **Comparer** pour voir les changements dans les fichiers et le registre. Filtre les **Ajouts**, **Modifications** ou **Retraits** et exporte les lignes visibles si tu souhaites les conserver.
4. Après une désinstallation, reviens dans **Suivi** et choisis **Vérifier les ajouts**. Le filtre **Encore présents** isole les chemins retrouvés. Les chemins absents et ceux que Plume ne peut pas vérifier restent distincts. Le rapport et son export conservent les ajouts initiaux.

Le relevé couvre une partie des dossiers de programmes et de données, le menu Démarrer et certaines clés du registre. Plume signale les relevés incomplets et les listes tronquées. Un autre logiciel peut avoir créé ou remplacé un élément au même chemin. Le suivi ne permet ni de déplacer ces éléments ni d’annuler l’installation.

Si une nouvelle inscription apparaît, Plume protège les dossiers et clés relevés avant l’installation lors de l’analyse des résidus de cette application. Cette protection se limite aux chemins observés dans le dernier rapport. Elle prend fin quand tu fermes Plume ou qu’un nouveau rapport remplace le précédent.

## Désinstaller et contrôler le résultat

1. Sauvegarde les données à conserver et ferme les applications concernées. Pour tes premiers essais, privilégie un système de test.
2. Choisis **Désinstaller**. Pour une seule application, règle **Résidus après désinstallation** avant de cliquer sur **Continuer**. Ce choix vaut pour cette opération.
3. Si tu demandes un point de restauration et que Plume ne peut pas le vérifier, le lot s’arrête avant la première application. Vérifie le produit et la commande dans la confirmation de Plume.
4. Attends la fin de l’assistant de l’éditeur. Il peut demander des droits supplémentaires, supprimer les préférences ou redémarrer Windows. Plume vérifie deux fois que l’entrée a disparu de Windows.

| Résidus après désinstallation | Après un retrait confirmé sans redémarrage |
| --- | --- |
| **Me demander** | Choisir le mode de recherche ou **Plus tard**. |
| **Recherche ciblée** | Rechercher les dossiers et clés habituels. |
| **Recherche approfondie** | Examiner aussi les raccourcis, associations et références système. |
| **Ne pas analyser** | Afficher le résultat du retrait sans lancer de recherche. |

Pour présélectionner un mode à chaque retrait individuel, ouvre **Réglages**, choisis le mode puis active **Analyse automatique après désinstallation**.

Si Windows répertorie encore l’application, **Désinstallation non confirmée** propose les deux recherches en lecture seule. Termine l’assistant, puis clique sur **Vérifier à nouveau**. Tu as jusqu’à cinq minutes pour vérifier la dernière tentative sans relancer le désinstalleur. Si Plume confirme alors le retrait, il te demande toujours quelle recherche lancer. Tu peux choisir **Plus tard**.

Vérifie les chemins trouvés. Dans les résultats, **F5** relance l’analyse sans relancer le désinstalleur. Une réinstallation détectée invalide l’analyse précédente. Ouvre alors la nouvelle fiche.

**Arrêter après celle-ci** laisse finir l’assistant déjà lancé. Un refus, une erreur, une demande de redémarrage ou une entrée toujours présente interrompt la file.

Pour certains produits, la confirmation affiche une note par famille, même en lot. Le guide de l’éditeur s’ouvre dans ton navigateur uniquement sur demande.

| Produit et guide de l’éditeur | Précaution |
| --- | --- |
| [Riot Vanguard, VALORANT et League of Legends](https://support.riotgames.com/fr-fr/riot/performance/uninstall-and-disable-vanguard) | Vérifie si les jeux que tu gardes ont besoin de Vanguard. |
| [Adobe Creative Cloud pour ordinateur](https://helpx.adobe.com/fr/creative-cloud/apps/manage-apps/creative-cloud-desktop-app/uninstall-creative-cloud-desktop-app.html) | Vérifie la synchronisation des fichiers et désinstalle les applications de la suite avant Creative Cloud. |
| [McAfee](https://www.mcafee.com/support/s/article/000001616?language=fr) | Après le redémarrage, conserve les dossiers restants. |
| [Norton](https://support.norton.com/sp/fr/fr/home/current/solutions/v15972972) | Ferme Norton. La désinstallation ne résilie pas ton abonnement. |
| [Autodesk](https://www.autodesk.com/fr/support/download-install/individuals/manage/uninstall-autodesk-software) | Garde les bibliothèques de matériaux si tu utilises encore un logiciel Autodesk. |

Plume garde en lecture seule les dossiers McAfee et les dossiers partagés Autodesk qu’il reconnaît, y compris les bibliothèques de matériaux. Cette protection s’applique aussi au retrait manuel. L’assistant de l’éditeur reste libre de modifier ces dossiers.

## Reprendre une recherche de résidus

Ouvre **Nettoyage → Résidus d’applications** pour reprendre une recherche.

- **Pendant la session**, choisis l’un des 20 derniers retraits confirmés sans redémarrage pour en relancer l’analyse. Le journal indique le mode, le nombre de résultats et si l’analyse était partielle.
- **Pour un retrait confirmé plus ancien**, utilise le nom conservé dans le journal. Quand tu fermes Plume, les références de désinstallation expirent. Vérifie chaque chemin car une autre application peut utiliser le même nom.
- Sous **Désinstallations non confirmées**, choisis **Examiner** pour lancer une recherche ciblée ou approfondie en lecture seule. Après avoir relancé Plume, cette option reste disponible si le nom du journal correspond à une seule application admissible de la liste. Le journal seul ne permet ni de confirmer le retrait ni de déplacer ces résultats.

Si le nom d’une application comporte un numéro de version, Plume peut repérer son dossier de profil sans ce numéro. Une recherche approfondie peut aussi repérer le dossier de son outil de mise à jour. Ces correspondances restent en lecture seule.

## Lire les références système

Lors d’une **Recherche approfondie**, le filtre **Système** regroupe les références à l’application par source. Plume compte les services, pilotes et tâches planifiées dont la cible correspond au programme. Un contrôle incomplet est signalé séparément.

Une référence peut subsister après un retrait réussi. Elle ne suffit pas à savoir si le composant est actif ou encore nécessaire. Plume ne le lance pas, ne le désactive pas et ne le supprime pas.

## Retrait manuel

Depuis **Nettoyage → Résidus d’applications**, cherche un nom précis ou choisis un dossier ou un fichier EXE. Le chemin sélectionné apparaît sous le champ. En modifiant le nom, tu repasses à une recherche par nom. Une correspondance de nom peut désigner des documents ou une autre application.

Avec un EXE, Plume examine son dossier parent. Seuls les dossiers de programme admissibles directement sous `%LOCALAPPDATA%\Programs` peuvent être déplacés en retrait manuel. Les autres emplacements choisis sont consultatifs. Le filtre **Déplaçables** apparaît si la liste mélange les deux types de résultats.

La recherche approfondie lit les cibles locales des raccourcis du Bureau et du menu Démarrer sans les ouvrir. Une abréviation du nom du programme peut être reconnue si le dossier et l’EXE déclaré concordent. Les références du registre et les raccourcis ainsi identifiés restent en lecture seule.

Plume vérifie aussi certaines paires éditeur/produit et les références de compatibilité Windows, y compris dans le journal de l’Assistant Compatibilité. Plume examine jusqu’à 8 192 noms par clé, sans lire les données de ces valeurs. Une limite atteinte ou un nom illisible entraîne un avertissement. Le rapport indique la clé et le nombre de correspondances. Ces références peuvent subsister après un retrait réussi.

Dans la fiche d’une application protégée, les fichiers restent en lecture seule. Si un désinstalleur EXE du compte courant est introuvable et que l’enregistrement est admissible, **Examiner l’entrée orpheline** permet de vérifier l’entrée avant de la masquer. La quarantaine permet de la rétablir. Masquer une entrée ne désinstalle pas son programme.

## Mettre de côté et restaurer

- Dans **Réglages**, ajoute les chemins à protéger. Les exclusions s’appliquent aux sélections de Plume, y compris les parents et sous-dossiers concernés. Elles ne s’appliquent pas aux assistants tiers.
- Vérifie les chemins, coche les éléments et choisis **Mettre en quarantaine**. Plume déplace les fichiers sur le même lecteur. L’espace reste occupé. Les clés utilisateur admissibles sont renommées et les entrées orphelines sont masquées.
- Dans **Quarantaine**, coche les éléments puis choisis **Restaurer**. Le dossier parent doit exister et la destination doit être libre. Si elle a été recréée, conserve séparément les deux versions. Si un dossier de programme a changé en quarantaine, Plume bloque son retour. Garde son contenu et son manifeste pour inspection.
- Pour un dossier **Programme local**, Plume vérifie aussi le contenu des fichiers par SHA-256. La limite est de 512 Mio, 8 192 entrées et 64 niveaux. Une ancienne quarantaine sans empreinte reste restaurable après avertissement. Son envoi à la Corbeille est bloqué.
- **Corbeille** s’applique aux fichiers et dossiers. Elle retire aussi leur manifeste de Plume. Si Windows propose une suppression définitive, annule pour préserver les données. Pour revenir depuis la Corbeille Windows, restaure le dossier entier, puis rouvre la quarantaine.

## Nettoyage et données locales

Dans **Nettoyage → Fichiers et caches**, les fichiers temporaires sont filtrés au premier niveau par extension, par ancienneté et par date de dernier accès. Windows peut fournir des dates incomplètes. Ferme les navigateurs avant de déplacer leurs caches. Les listes de documents récents ciblent les raccourcis locaux `.lnk`.

**Outils Windows** regroupe les raccourcis système, dont **Créer un point de restauration**.

Le journal et la quarantaine se trouvent dans `%LOCALAPPDATA%\Plume-Data`. Les préférences et exclusions sont dans le profil WebView2. Les entrées de démarrage suspendues sont sous `HKCU\Software\Plume\Suspended`. Avant de cesser d’utiliser Plume, restaure les éléments et les démarrages à conserver.

Les rapports CSV, texte et HTML peuvent révéler les programmes installés et des chemins personnels. Garde les rapports et sauvegardes `.reg` en lieu sûr.

[Retour à l’accueil](../README.md)
