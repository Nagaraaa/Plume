# Historique

## 0.13.0 · 16 décembre 2026

- Sur les petits écrans, Plume s’ouvre en grand si la barre des tâches risque de masquer les commandes.
- Profils de KeePass, VLC et Notepad++ vérifiés avant et après désinstallation. Un dossier qui contient des données personnelles reconnues reste en place.
- En mode Avancé, retrait réversible de certaines entrées d’historique de raccourcis et de notifications. Chaque valeur se coche individuellement. Les clés Windows partagées restent en place.
- Sauvegarde et restauration de réglages machine 32 et 64 bits, y compris certaines arborescences et le réglage de langue de l’installeur Notepad++.
- Retrait et restauration des réglages reconnus de WinDirStat, HeidiSQL et KDiff3, du dossier vide de HeidiSQL, des dossiers initiaux de Greenshot et de la liste de lecture par défaut de MPC-HC.
- Historique des raccourcis de PuTTY, Node.js, KDiff3 et HandBrake vérifié à partir de l’installation et de la cible réelle du raccourci.

## 0.12.8 · 16 décembre 2026

- Après une désinstallation, Plume peut retirer et restaurer certains caches, dossiers de réglages et clés utilisateur avec leurs sous-clés. Les éléments qui nécessitent un choix individuel restent exclus de **Tout sélectionner**.
- Le scan Avancé laisse plus de temps à Windows pour lister les tâches planifiées tant que la lecture progresse. Les résultats indiquent quelle vérification a été interrompue.
- Si un document apparaît dans un dossier ProgramData pendant la confirmation, Plume refuse le retrait et vérifie que la fiche de récupération provisoire peut être effacée sans risque.

## 0.12.7 · 15 décembre 2026

- Après une mise à jour, Plume résume en trois points maximum les changements depuis ta version précédente. Tu peux relire ce résumé dans Réglages, puis ouvrir l’historique pour les détails.
- Avant l’installation, Plume peut aussi afficher les nouveautés de deux versions publiques intermédiaires si leurs notes signées sont disponibles.

## 0.12.6 · 15 décembre 2026

Première préversion publique depuis la 0.9.2. Elle regroupe les améliorations des versions intermédiaires ci-dessous.

- Après la désinstallation, choisis **Normal** ou **Avancé**, lance le scan et sélectionne les fichiers, raccourcis et clés à retirer. **Voir pourquoi** explique quels éléments garder.
- Après une autorisation Windows, la confirmation reste devant Plume et reprend son thème et sa langue. **Annuler**, **Échap** et la fermeture de la fenêtre conservent la sélection sans afficher d’erreur. Une restauration annulée conserve la sauvegarde.

- Les deux modes proposent certaines clés HKLM vérifiées. Coche chaque clé séparément. La confirmation signale que tous les comptes Windows sont concernés.
- Le retrait garde la clé sous un nom de sauvegarde. **Restaurer** lui rend son nom d’origine sans écraser un réglage existant. Les clés partagées ou sans preuve préalable restent protégées.

## 0.12.5 · Version locale

- Les raccourcis vérifiés du Bureau et du menu Démarrer du compte sont sélectionnables en mode Normal et Avancé. Le retrait demande confirmation. **Restaurer** remet le fichier à sa place sans écrasement.
- Les raccourcis communs aux comptes Windows restent protégés. La liste explique pourquoi.

## 0.12.4 · Version locale

- Dans **Applications** et **Résidus**, le nombre d’éléments conservés et la consigne de ne pas les supprimer restent visibles. **Voir pourquoi** affiche le motif de chaque ligne.
- Une autre édition encore installée peut bloquer le retrait d’une clé utilisateur ou d’un dossier, y compris après un changement de casse ou de version. Aucun nouveau type de suppression.

## 0.12.3 · Version locale

- Après une désinstallation, choisis **Normal** ou **Avancé**, puis **Scanner**. Le scan automatique est retiré, même sur les anciens profils.
- Les dossiers et le registre sont regroupés sur une page. **Tout sélectionner** cible les éléments vérifiés. **Supprimer la sélection** demande confirmation. Le lien **Restaurer** ouvre **Récupération**.
- **Éléments laissés en place** affiche les motifs de conservation. Les dossiers admissibles à la Corbeille proposent **Retirer avec Windows**.
- Dans les résultats détaillés de **Résidus** et dans **Récupération**, les actions d’une ligne et de son menu ne concernent que cet élément.
- Une recherche par nom seul reste en lecture seule. Un programme choisi ne rend plus déplaçables d’autres dossiers portant le même nom.

## 0.12.2 · Version locale

- Dans Temp, la recherche approfondie reconnaît les différences de casse des lettres accentuées et écarte les caches qui portent aussi le nom d’une autre application installée. Les noms sans accent restent distincts et les dossiers détectés restent en lecture seule.

## 0.12.1 · Version locale

- La recherche approfondie écarte les dossiers au nom proche attribués à une autre application installée.
- Après un retrait confirmé, les dossiers Temp au nom exact du produit et de son dossier d’installation peuvent apparaître en lecture seule. Les droits de nettoyage restent inchangés.

## 0.12.0 · Version locale

- Après une désinstallation individuelle confirmée, la recherche ciblée s’ouvre directement dans **Applications**. **Recherche approfondie** et **Détails** restent facultatifs.
- Une confirmation suffit pour mettre le groupe vérifié en quarantaine. On peut aussi cocher uniquement les éléments voulus. Les profils Roaming et les opérations Windows restent à part.
- Après un refus Windows, Plume indique si le dossier est resté intact. La sélection des autres lignes est préservée. On peut terminer ou réessayer.

## 0.11.0 · Version locale

- Après un retrait confirmé, le groupe **À vérifier** permet de cocher des résidus protégés contrôlés par Plume. Les sélections globales les laissent de côté.
- Les dossiers d’installation vides admissibles et les dossiers vérifiés de Logi Options+ vont à la Corbeille Windows.
- Les réglages du registre d’Options+ peuvent être mis en quarantaine et restaurés. Les services, les pilotes et les emplacements partagés restent verrouillés.

## 0.10.0 · Version locale

- Une désinstallation simple ouvre directement la confirmation de Plume. Une fois le retrait confirmé, choisis une recherche ciblée ou approfondie, ou reporte le scan.
- Plume suit les assistants lents pendant 30 minutes au maximum tant que la fenêtre de choix est ouverte. **Résidus** permet de reprendre une recherche depuis la liste des applications récentes.
- Clique sur une ligne pour la cocher, utilise **Maj** pour sélectionner une plage ou **Tout sélectionner** pour les éléments disponibles. Une sélection masquée par un filtre doit être réaffichée avant toute action.
- **Outils** regroupe le suivi d’installation, le démarrage et le nettoyage des fichiers et caches.
- La commande reconnue de Logi Options+ demande les droits administrateur après vérification de la signature Logitech. Plume signale aussi les dossiers et la clé utilisateur propres à ce produit.

## 0.9.2 · 14 décembre 2026

- Quand tu confirmes une désinstallation individuelle, choisis **Me demander**, **Recherche ciblée**, **Recherche approfondie** ou **Ne pas analyser**.
- Si Windows répertorie encore l’application, les deux recherches restent en lecture seule. Tu as jusqu’à cinq minutes pour cliquer sur **Vérifier à nouveau** sans relancer le désinstalleur. Une fois le retrait confirmé, Plume te redonne le choix.
- **Nettoyage → Résidus d’applications → Désinstallations non confirmées** permet de revoir les applications correspondantes en lecture seule, même après avoir relancé Plume.
- Le suivi d’installation précise quand lancer la comparaison des fichiers et du registre et comment vérifier les ajouts après la désinstallation.
- Plume retrouve certains dossiers dont le nom diffère du nom affiché quand les chemins du programme et du désinstalleur concordent. Ils restent en lecture seule.

## 0.9.1 · 14 décembre 2026

- Les confirmations des actions sensibles suivent le thème clair ou sombre de Plume. **Annuler** reste le choix par défaut. Appuie sur **Échap** ou ferme la fenêtre pour annuler.
- Plume utilise une boîte de dialogue Windows en mode contraste élevé ou si la confirmation personnalisée est indisponible. Les sélecteurs de fichiers, l’UAC, les autres fenêtres de Windows et les désinstalleurs tiers gardent leur apparence.
- Échap referme le menu d’export ou les options de recherche sans quitter l’analyse ni la fiche de l’application.

## 0.9.0 · 14 décembre 2026

- Après le retrait confirmé d’une seule application sans redémarrage, choisis **Recherche ciblée**, **Recherche approfondie** ou **Plus tard**. Ce choix revient pour tous les profils. Tu peux réactiver **Analyse automatique après désinstallation** dans **Réglages** pour les retraits individuels.
- **Nettoyage → Résidus d’applications** permet de reprendre l’analyse des 20 derniers retraits confirmés de la session. Pour les retraits plus anciens, vérifie les résultats de la recherche par nom proposée à partir du journal. Les références expirent à la fermeture de Plume.
- Le journal indique le mode, le nombre de résultats et les analyses partielles après une désinstallation confirmée.
- Plume signale en lecture seule certains dossiers de profil et de mise à jour associés aux applications dont le nom contient une version.
- **Nettoyage → Fichiers et caches** regroupe les autres opérations de nettoyage. Les raccourcis système, dont **Créer un point de restauration**, se trouvent dans **Outils Windows**.

## 0.8.3 · 14 décembre 2026

- Un tutoriel en quatre étapes illustrées présente la désinstallation et la quarantaine avec des exemples fictifs. Il s’ouvre au premier lancement sur un profil vierge et reste accessible dans **Réglages** et **Quarantaine**.

## 0.8.2 · 14 décembre 2026

- Les réglages de mise à jour et les consignes de suivi sont plus courts. La mention « Préversion » apparaît sur la version proposée.

## 0.8.1 · 14 décembre 2026

- Au premier lancement après une mise à jour, Plume affiche les numéros des deux versions au-dessus des nouveautés. Le message disparaît à la fermeture de la fenêtre.

## 0.8.0 · 14 décembre 2026

- **Réglages → Mises à jour** permet de vérifier les nouvelles versions, préversions comprises. La vérification au démarrage est facultative.
- Plume résume les nouveautés avant et après l’installation. Les résumés des versions précédentes restent consultables.
- Après confirmation, Plume vérifie le manifeste signé et le fichier téléchargé, garde l’ancien exécutable dans le même dossier et redémarre. Le passage de la 0.7.0 à la 0.8.0 nécessite un téléchargement manuel.

## 0.7.0 · 14 décembre 2026

- **Réglages → Langue** permet de passer du français à l’anglais sans redémarrage. Le choix reste enregistré pour les prochaines sessions.
- Les confirmations de Plume et les rapports suivent la langue choisie. Les noms d’applications, les chemins et les commandes restent inchangés.
- Chaque README présente les captures dans sa langue.

## 0.6.0 · 14 décembre 2026

- **Suivi** compare deux relevés avant et après installation. Tu peux filtrer et exporter les changements, puis vérifier si les chemins ajoutés existent encore.
- Pour une application nouvellement inscrite, les dossiers et clés observés avant l’installation restent en lecture seule lors de l’analyse des résidus tant que le dernier rapport est en mémoire.
- La recherche approfondie compte les références aux programmes dans les services, les pilotes et les tâches planifiées. Les vérifications incomplètes sont signalées séparément.
- Plume retrouve aussi les références du journal de compatibilité Windows. La limite passe de 512 à 8 192 noms par clé de compatibilité.
- La confirmation affiche des précautions et des guides officiels pour certains produits Adobe, McAfee, Norton et Autodesk. Plume protège les dossiers McAfee et les dossiers partagés Autodesk reconnus.

## 0.5.2 · 14 décembre 2026

- Avant de désinstaller Riot Vanguard, VALORANT ou League of Legends, une note indique les jeux qui utilisent encore Vanguard et donne accès au guide de Riot. Elle apparaît une seule fois par lot.

## 0.5.1 · 14 décembre 2026

- Une réinstallation invalide l’ancienne analyse. Plume revérifie le programme après confirmation et retire les résultats périmés en cas d’échec.
- La restauration vérifie le contenu et la destination. Elle conserve les éléments incomplets en quarantaine et retire la fiche d’origine après un retour réussi.
- Le retrait manuel reconnaît les dossiers portant le numéro de version principale quand le nom, la version, le chemin et le désinstalleur concordent. Un chemin avec ou sans barre finale ne compte plus deux fois.
- L’analyse laisse un court délai aux désinstalleurs locaux qui terminent en arrière-plan. Pour les MSI, Plume interroge Windows Installer pour distinguer une installation par compte d’une installation pour tout le PC.

## 0.5.0 · 14 décembre 2026

- La loupe permet de chercher par nom, éditeur, version, emplacement, site ou commentaire. Un filtre distinct isole les désinstalleurs manquants, les logiciels protégés, les logiciels désinstallables et les installations partagées.
- **Maj + clic** étend la sélection. **Maj + F10** ouvre le menu de la ligne. Dans **Démarrage**, la commande peut être copiée.
- La fiche indique les autres logiciels qui utilisent le même dossier. Plume revérifie les inscriptions après confirmation et bloque la mise en quarantaine des données ambiguës.
- L’analyse approfondie reconnaît certaines abréviations, les chemins éditeur/produit et des références de compatibilité Windows. Ces nouveaux indices restent en lecture seule.

## 0.4.1 · 14 décembre 2026

- Les libellés sont plus courts. Le bouclier indique les éléments en lecture seule. La version et la licence se trouvent dans **Réglages** → **À propos**.
- La confirmation de mise en quarantaine précise les conséquences pour les éléments cochés.

## 0.4.0 · 14 décembre 2026

- Dans **Nettoyage**, une sélection par dossier ou par EXE conserve le chemin choisi pour les réanalyses. Le filtre **Déplaçables** masque les références en lecture seule.
- La recherche approfondie examine les raccourcis locaux du Bureau et des menus Démarrer, les chemins d’applications enregistrés, les commandes de démarrage et les dossiers LocalLow.
- Les fichiers de programme sont vérifiés par SHA-256 lors de la mise en quarantaine et avant la restauration ou le transfert à la Corbeille.
- Plume recontrôle les inscriptions des programmes classiques après la confirmation de l’utilisateur. Un nouvel occupant du dossier bloque le déplacement.

## 0.3.2 · 14 décembre 2026

- Les applications protégées restent en lecture seule pendant la recherche de fichiers. Le masquage d’une entrée orpheline exige une vérification distincte.
- Un dossier local portant le nom du logiciel reste protégé si le dossier d’installation déclaré est différent.
- La restauration d’un dossier de programme s’arrête si sa taille ou ses métadonnées ont changé depuis sa mise en quarantaine.
- Les contrôles qui lisent un profil Windows réel sont désormais facultatifs.

## 0.3.1

- La recherche approfondie relève les références exactes dans « Ouvrir avec » et les choix d’application par défaut. Ces résultats sont en lecture seule.

## 0.3.0

- L’analyse peut être relancée après une désinstallation sans rappeler l’assistant de l’éditeur.
- La recherche approfondie compare les nouvelles copies temporaires du désinstalleur par empreinte SHA-256.
