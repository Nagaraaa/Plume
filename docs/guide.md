# Utiliser Plume

Ce guide décrit la préversion **0.13.0**.

Plume fonctionne sans installation. Utilise une seule instance à la fois sur un compte Windows standard. Les différents exemplaires partagent le même journal et la même quarantaine.

## Découvrir Plume

Le tutoriel s’ouvre automatiquement au premier lancement sur un profil vierge. Ses quatre étapes illustrées montrent comment désinstaller une application, choisir les résidus à retirer et les restaurer. Les exemples sont fictifs et le tutoriel ne modifie aucun fichier.

Clique sur **Passer** ou appuie sur **Échap** pour quitter le tutoriel. Pour le revoir, choisis **Tutoriel** dans **Réglages** ou **Récupération**.

## Choisir la langue

Dans **Réglages → Langue**, choisis **Français** ou **English**. Le changement est immédiat. Pour revenir au français, ouvre **Settings → Language → Français**.

Les profils existants restent en français. Au premier lancement sur un nouveau profil, Plume utilise le français si la langue du système commence par « fr », sinon l’anglais. Les désinstalleurs des éditeurs et les fenêtres de Windows gardent leurs propres réglages.

## Confirmer ou annuler une action

Pour les actions sensibles, Plume affiche une confirmation dans son thème clair ou sombre. **Annuler** est sélectionné par défaut. Tu peux aussi appuyer sur **Échap** ou fermer la fenêtre pour annuler l’action.

Plume utilise une boîte de dialogue Windows si le contraste élevé est activé ou si sa propre confirmation est indisponible. Les sélecteurs de fichiers, les demandes d’autorisation administrateur (UAC), les autres fenêtres de Windows et les désinstalleurs tiers gardent leur apparence.

## Mettre à jour Plume

**Tu utilises la 0.7.0 ou une version antérieure ?** Ferme Plume et [télécharge la 0.13.0 sur GitHub](https://github.com/Nagaraaa/Plume/releases/tag/v0.13.0). Tu peux lancer `Plume.exe` seul ou extraire `Plume-v0.13.0-windows-x64.zip` dans un nouveau dossier pour obtenir aussi les guides. Plume lit lui-même le fichier `plume-update.json` lors des vérifications suivantes.

À partir de la 0.8.0, utilise **Réglages → Mises à jour**.

1. Clique sur **Vérifier maintenant**. Plume recherche une version plus récente sur GitHub, préversions comprises. L’option **Vérifier au démarrage**, désactivée par défaut, lance une vérification dès son activation puis à chaque démarrage.
2. Lis le résumé des nouveautés. Termine ou annule tout suivi en cours. Exporte le rapport si tu veux le conserver, car le redémarrage efface le rapport en mémoire.
3. Choisis **Installer et relancer** puis confirme dans la fenêtre de Plume. L’application vérifie le téléchargement, remplace son exécutable et redémarre. Plume résume en trois points maximum les nouveautés depuis ta version précédente. Ouvre **Historique des versions** pour lire le détail.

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

1. Ouvre **Outils → Suivre une installation** et clique sur **Démarrer le suivi**. Attends que Plume affiche **Installez l’application**.
2. Lance toi-même l’installateur. Garde Plume ouvert et évite d’installer ou de mettre à jour d’autres applications en même temps.
3. Une fois l’assistant terminé, reviens dans **Suivi en cours** et clique sur **Comparer**. Filtre les **Ajouts**, **Modifications** ou **Retraits** et exporte les lignes visibles si tu souhaites les conserver.
4. Après la désinstallation, retrouve le rapport dans **Outils → Suivre une installation** et choisis **Vérifier les ajouts**. Le filtre **Encore présents** isole les chemins retrouvés. Les chemins absents et ceux que Plume ne peut pas vérifier restent distincts. Le rapport et son export conservent les ajouts initiaux.

Le relevé couvre une partie des dossiers de programmes et de données, le menu Démarrer et certaines clés du registre. Plume signale les relevés incomplets et les listes tronquées. Un autre logiciel peut avoir créé ou remplacé un élément au même chemin. Le suivi ne permet ni de déplacer ces éléments ni d’annuler l’installation.

Si une nouvelle inscription apparaît, Plume protège les dossiers et clés relevés avant l’installation lors de l’analyse des résidus de cette application. Cette protection se limite aux chemins observés dans le dernier rapport. Elle prend fin quand tu fermes Plume ou qu’un nouveau rapport remplace le précédent.

## Désinstaller et contrôler le résultat

1. Sauvegarde les données à conserver et ferme les applications concernées. Pour tes premiers essais, privilégie un système de test.
2. Dans **Applications**, choisis **Désinstaller**. Vérifie le nom et la commande avant de confirmer. L’assistant de l’éditeur peut demander des droits supplémentaires, supprimer les préférences ou redémarrer Windows.
3. Une fois le retrait confirmé par Windows, choisis **Normal** pour les dossiers habituels et le registre, ou **Avancé** pour examiner davantage de raccourcis et les traces système. Clique sur **Scanner**. **Plus tard** te ramène aux applications.
4. Dans **Fichiers et dossiers** et **Registre**, coche les éléments à retirer. **Tout sélectionner** coche seulement les éléments vérifiés. Les clés HKLM, les profils personnels et les dossiers nécessitant Windows se choisissent séparément.
5. Clique sur **Supprimer la sélection**, vérifie les chemins et confirme. Les éléments sauvegardés par Plume restent récupérables par **Restaurer**. Ils occupent toujours de la place sur le disque.
6. Si un dossier exige **Retirer avec Windows**, la confirmation précise que le dossier ira dans la Corbeille Windows. Annule si Windows propose une suppression définitive. En cas de refus, tu peux **Réessayer** ou **Terminer**.
7. Les **éléments conservés** ne demandent aucune action. Ne les supprime pas à la main. Clique sur **Voir pourquoi** pour connaître le motif de chaque ligne. **Terminer** revient aux applications. **Aucun résidu trouvé** vaut pour les emplacements vérifiés.

Le scan attend toujours ton choix après un retrait individuel. L’ancien réglage de scan automatique n’est plus utilisé. Les recherches lancées depuis une fiche suivent le réglage **Recherches manuelles**.

Pour créer un **point de restauration**, fais un clic droit sur l’application, choisis **Options de désinstallation** et coche **Créer un point de restauration**. Pour le demander par défaut, active **Réglages → Point de restauration avant désinstallation**. Si Plume ne peut pas vérifier le point demandé, il ne lance aucun désinstalleur.

Pour un **lot**, coche les applications, vérifie la liste puis clique sur **Continuer**. Confirme chaque commande séparément. **Arrêter après celle-ci** laisse finir l’assistant en cours. Un refus, une erreur, une demande de redémarrage ou une entrée toujours présente interrompt la file. Dans **Résultat**, choisis les retraits à analyser.

Si Windows répertorie encore l’application, laisse la fenêtre **Désinstallation non confirmée** ouverte. Plume vérifie automatiquement la dernière tentative pendant 30 minutes au maximum. **Vérifier à nouveau** lance un contrôle immédiat sans relancer le désinstalleur. En attendant, les deux recherches sont en lecture seule. **Retour** rouvre le choix après cet aperçu.

Pour l’installation reconnue de **Logi Options+**, Plume vérifie la commande et la signature du désinstalleur Logitech avant de demander une autorisation administrateur à Windows. Si la vérification échoue, utilise les paramètres Windows.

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

Dans **Résidus**, choisis une ligne pour reprendre une recherche.

- **Désinstallations récentes** regroupe jusqu’à 20 retraits confirmés. Après avoir fermé Plume, **Analyser** utilise le nom du journal. Une recherche par nom seul reste en lecture seule.
- **Retraits à vérifier** propose **Examiner** pour un aperçu en lecture seule. Si l’entrée a disparu depuis la dernière vérification, **Analyser** permet une recherche par nom. Le journal seul ne confirme aucun retrait.
- **Rechercher une autre application** ouvre la recherche manuelle. Elle est repliée quand Plume propose des retraits.

Dans les résultats, change le **Mode de recherche** ou appuie sur **F5** pour relancer l’analyse sans rouvrir le désinstalleur. Une réinstallation détectée invalide l’analyse précédente.

Si le nom d’une application comporte un numéro de version, Plume peut repérer son dossier de profil sans ce numéro. Une recherche approfondie peut aussi repérer le dossier de son outil de mise à jour. Ces correspondances restent en lecture seule.

## Lire les références système

Lors d’une **Recherche approfondie**, le filtre **Système** regroupe les références à l’application par source. Plume compte les services, pilotes et tâches planifiées dont la cible correspond au programme. Si un contrôle reste incomplet, les résultats indiquent la source concernée. Pour réessayer, appuie sur **F5**.

Une référence peut subsister après un retrait réussi. Elle ne suffit pas à savoir si le composant est actif ou encore nécessaire. Plume ne le lance pas, ne le désactive pas et ne le supprime pas.

## Retrait manuel

Dans **Résidus → Rechercher une autre application**, choisis un dossier ou un fichier EXE. Sélectionne **Retrait manuel** puis **Rechercher**. Le chemin choisi apparaît sous le champ. Modifier le nom annule le choix du chemin. Les deux modes de recherche par nom restent en lecture seule.

Avec un EXE, Plume examine son dossier parent. Seuls les dossiers de programme admissibles directement sous `%LOCALAPPDATA%\Programs` peuvent être déplacés en retrait manuel. Les autres emplacements choisis sont consultatifs. Le filtre **Déplaçables** apparaît si la liste mélange les deux types de résultats.

### Retirer un réglage commun à tous les comptes Windows

Après une désinstallation lancée dans Plume, garde la fenêtre ouverte. Choisis **Normal** ou **Avancé** et clique sur **Scanner**. Dans **Registre**, coche la clé HKLM vérifiée, puis clique sur **Supprimer la sélection**. Vérifie le chemin et confirme. Si Windows demande une autorisation, contrôle aussi le chemin dans la confirmation qui suit. Si tu annules dans Plume ou dans Windows, la clé reste en place et ta sélection est conservée. Si tu annules une restauration, la sauvegarde reste disponible.

Plume renomme la clé dans la même branche du registre et conserve une fiche dans ton profil. Pour revenir en arrière, ouvre **Récupération** et clique sur **Restaurer**. Plume ne remplace jamais une clé existante. Il bloque aussi le retour si la sauvegarde a changé ou si un autre programme peut utiliser cet emplacement.

Cette sauvegarde dépend de la branche d’origine et de ta fiche de récupération. Garde-les intactes. Plume peut sauvegarder certaines clés 32 et 64 bits, y compris leurs sous-clés de réglages reconnues. Les branches partagées et les clés sans preuve vérifiée avant la désinstallation restent en place.

### Choisir les préférences et l’historique

Si tu veux récupérer tes réglages en réinstallant KeePass, VLC ou Notepad++, laisse le profil décoché. Plume vérifie le contenu des dossiers reconnus avant de les proposer. Un coffre KeePass ou un document inattendu empêche le retrait du profil.

Les réglages de WinDirStat, HeidiSQL et KDiff3 se cochent séparément. Plume peut aussi proposer un dossier HeidiSQL vide, la liste de lecture par défaut de MPC-HC ou les préférences et le journal de Greenshot. Laisse la ligne décochée si tu veux retrouver ces données plus tard. Une session enregistrée dans HeidiSQL ou une liste de lecture personnalisée reste en place.

En mode **Avancé**, coche individuellement les entrées **Historique du raccourci** ou **Historique des notifications** qui t’intéressent. Chaque ligne concerne une valeur précise de ton compte. Les autres entrées de la clé restent intactes. Pour revenir en arrière, choisis **Récupération → Restaurer** avant de réinstaller l’application. Si Windows a réutilisé l’emplacement, Plume conserve la sauvegarde et refuse d’écraser la nouvelle valeur.

### Caches et réglages de l’application

Le scan **Avancé** peut proposer certains caches temporaires et copies de préférences. Plume peut aussi restaurer une clé utilisateur avec ses sous-clés lorsqu’il a vérifié toute la branche. Coche ces éléments un par un. Si tu comptes réinstaller l’application, garde les réglages que tu veux réutiliser.

Certains dossiers vérifiés de ProgramData concernent tous les comptes. Plume peut demander une autorisation Windows pour les retirer ou les restaurer. Si le contenu change pendant la confirmation, le retrait est bloqué. Les éléments sauvegardés occupent toujours de l’espace sur le disque.

### Retirer et restaurer un raccourci

Après une désinstallation lancée dans Plume, choisis **Normal** ou **Avancé**, puis **Scanner**. Coche le raccourci dans **Fichiers et dossiers**, clique sur **Supprimer la sélection** et confirme. Plume conserve le fichier pour que tu puisses revenir en arrière.

**Restaurer** remet le raccourci à son emplacement d’origine. Un fichier qui porte déjà le même nom reste intact. Restaurer un raccourci ne réinstalle pas son programme.

Plume vérifie les raccourcis personnels au nom exact du produit, directement sur le Bureau local et à la racine du menu Démarrer du compte. Les raccourcis publics, personnalisés avec des arguments, modifiés ou de provenance incertaine sont conservés. Une recherche par nom après un redémarrage ne suffit pas pour autoriser le retrait.

Plume vérifie aussi certaines paires éditeur/produit et les références de compatibilité Windows, y compris dans le journal de l’Assistant Compatibilité. Plume examine jusqu’à 8 192 noms par clé, sans lire les données de ces valeurs. Une limite atteinte ou un nom illisible entraîne un avertissement. Le rapport indique la clé et le nombre de correspondances. Ces références peuvent subsister après un retrait réussi.

Dans la fiche d’une application protégée, les fichiers restent en lecture seule. Si un désinstalleur EXE du compte courant est introuvable et que l’enregistrement est admissible, **Examiner l’entrée orpheline** permet de vérifier l’entrée avant de la masquer. La quarantaine permet de la rétablir. Masquer une entrée ne désinstalle pas son programme.

## Mettre de côté et restaurer

Dans les résultats détaillés de **Résidus**, pour un seul dossier ou une seule clé, clique sur **Mettre en quarantaine** sur sa ligne, puis vérifie le chemin et confirme. L’action est également accessible par clic droit ou par **…**. Les autres cases cochées restent inchangées. Pour annuler le déplacement, ouvre **Récupération**, clique sur **Restaurer** sur la ligne et confirme.

Une ligne verrouillée précise la raison. Les valeurs d’une clé partagée, les clés système et les dossiers dont le contenu ne peut pas être vérifié restent en place. **Copier le chemin** sert à conserver la référence.

Pour les dossiers admissibles qui nécessitent une intervention de Windows, utilise **Retirer avec Windows**. Windows peut demander ton accord et gère la restauration depuis sa Corbeille. Après un refus, tu peux terminer ou réessayer depuis la ligne.

- Après le retrait, choisis **Avancé** pour inclure les copies temporaires du désinstalleur. Un dossier de Temp au nom exact de l’application peut apparaître en lecture seule. Plume ne parcourt pas le contenu de ce dossier et ne le met pas en quarantaine.
- Les dossiers au nom proche que Plume peut attribuer à une autre application installée sont écartés. Une correspondance exacte de la cible reste visible.
- Dans les résultats détaillés ouverts depuis **Résidus**, sous **À vérifier**, coche les lignes voulues ou clique sur **Sélectionner ce groupe**. **Retirer la sélection** envoie les dossiers indiqués à la Corbeille Windows et place les autres éléments sélectionnés en quarantaine. Le récapitulatif indique les deux totaux.
- Le cache de l’installeur peut être illisible sans droits administrateur. Dans ce cas Plume le laisse verrouillé. La présence d’un nom de dossier ne suffit pas pour autoriser son retrait.
- Pour Options+, les dossiers vérifiés se restaurent depuis la Corbeille Windows, les réglages du registre depuis **Récupération**. Si Windows propose une suppression définitive, annule.
- Dans cette vue avec filtres, **Tout sélectionner** laisse le groupe **À vérifier** de côté. **Maj + clic** étend la sélection. Si un filtre masque des éléments cochés, clique sur **Afficher tout** avant de continuer. Le compteur des **éléments conservés** suit les filtres. Ces lignes ne peuvent pas être cochées.
- Dans **Réglages**, ajoute les chemins à protéger. Les exclusions s’appliquent aux sélections de Plume, y compris les parents et sous-dossiers concernés. Elles ne s’appliquent pas aux assistants tiers.
- Vérifie les chemins, coche les éléments et choisis **Mettre en quarantaine**. Plume déplace les fichiers sur le même lecteur. L’espace reste occupé. Les clés admissibles sont renommées et les entrées orphelines sont masquées.
- Dans **Récupération**, coche les éléments puis choisis **Restaurer**. Le dossier parent doit exister et la destination doit être libre. Si elle a été recréée, conserve séparément les deux versions. Si un dossier de programme a changé en quarantaine, Plume bloque son retour. Garde son contenu et son manifeste pour inspection.
- Pour un dossier **Programme local**, Plume vérifie aussi le contenu des fichiers par SHA-256. La limite est de 512 Mio, 8 192 entrées et 64 niveaux. Une ancienne quarantaine sans empreinte reste restaurable après avertissement. Son envoi à la Corbeille est bloqué.
- **Corbeille** s’applique aux fichiers et dossiers. Elle retire aussi leur manifeste de Plume. Si Windows propose une suppression définitive, annule pour préserver les données. Pour revenir depuis la Corbeille Windows, restaure le dossier entier, puis rouvre la quarantaine.

## Nettoyage et données locales

Dans **Outils → Fichiers et caches**, les fichiers temporaires sont filtrés au premier niveau par extension, par ancienneté et par date de dernier accès. Windows peut fournir des dates incomplètes. Ferme les navigateurs avant de déplacer leurs caches. Les listes de documents récents ciblent les raccourcis locaux `.lnk`.

**Outils** donne aussi accès à **Démarrage** et aux raccourcis Windows, dont **Créer un point de restauration**.

Le journal et la quarantaine se trouvent dans `%LOCALAPPDATA%\Plume-Data`. Les préférences et exclusions sont dans le profil WebView2. Les entrées de démarrage suspendues sont sous `HKCU\Software\Plume\Suspended`. Avant de cesser d’utiliser Plume, restaure les éléments et les démarrages à conserver.

Les rapports CSV, texte et HTML peuvent révéler les programmes installés et des chemins personnels. Garde les rapports et sauvegardes `.reg` en lieu sûr.

[Retour à l’accueil](../README.md)
