# Historique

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
