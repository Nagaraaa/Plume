<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Désinstalle une application Windows et choisis ce que tu gardes.</strong><br>
  Français et anglais · <a href="LICENSE">MIT</a> · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://nagaraaa.github.io/Plume/?lang=fr"><strong>Essayer la démo</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.13.0"><strong>Télécharger 0.13.0</strong></a><br>
  Windows x64 · <strong>Préversion non signée</strong>
</p>

Dans ton navigateur, désinstalle une application fictive et restaure ses fichiers depuis la quarantaine. La démo n’accède pas à ton PC.

![Liste des applications et fiche d’Atlas Studio avec sa taille déclarée et la mesure du dossier](docs/images/detail.png)

Quand tu retires une application, ses réglages et ses caches peuvent rester sur le disque. Plume lance le désinstalleur de l’éditeur et vérifie que Windows a retiré l’entrée. Tu peux ensuite examiner les traces, garder tes réglages pour une réinstallation ou déplacer les éléments sélectionnés en quarantaine.

[Compiler Plume](#compiler-sur-windows) · [Versions publiées](https://github.com/Nagaraaa/Plume/releases) · [Guide](docs/guide.md)

## Premier essai

Mesure un dossier sans rien désinstaller. Plume nécessite WebView2 et Windows PowerShell 5.1.

1. Extrais le ZIP portable (`Plume-v0.13.0-windows-x64.zip`) puis lance `Plume.exe` avec ton compte habituel.
   Sur un nouveau profil, tu peux choisir **Passer** et revoir les quatre étapes du tutoriel dans **Réglages** ou **Récupération**.
2. Dans **Applications**, clique sur le nom d’une application dont la fiche indique un **Emplacement**.
3. Sous **Sur le disque**, clique sur **Mesurer**. Compare le résultat à la **Taille déclarée**. Le signe `≥` indique une mesure partielle.

**Rechercher les résidus** affiche les chemins sans rien déplacer. Une application encore installée peut utiliser les fichiers trouvés. Appuie sur <kbd>Échap</kbd> pour revenir sans rien cocher.

<sub>Résultat inattendu ? [Indique l’étape et le résultat attendu](https://github.com/Nagaraaa/Plume/issues/new?template=bug.md) avec des noms et des chemins fictifs.</sub>

Pour changer de langue, ouvre **Réglages → Langue**. Si Plume s’ouvre en anglais, choisis **Settings → Language → Français**. Plume mémorise ton choix.

<details>
<summary>Langue et thème</summary>

![Réglages de Plume en français](docs/images/langue.png)

Les confirmations des actions sensibles suivent le thème clair ou sombre de Plume. **Annuler** est le choix par défaut. Appuie sur <kbd>Échap</kbd> ou ferme la fenêtre pour annuler. En mode contraste élevé ou si la fenêtre de Plume est indisponible, Windows affiche sa boîte de dialogue.

Les sélecteurs de fichiers, les demandes d’autorisation administrateur, les autres fenêtres de Windows et les désinstalleurs tiers gardent leur apparence.

</details>

> [!IMPORTANT]
> Utilise un environnement de test pour les désinstallations. La quarantaine peut restaurer les éléments que Plume a déplacés. Elle ne peut pas annuler les actions du désinstalleur de l’éditeur. Les fichiers en quarantaine occupent toujours de l’espace.

Appuie sur <kbd>Ctrl</kbd> + <kbd>F</kbd> pour rechercher une application. La loupe permet de cibler un champ. Le filtre **Dossier partagé** regroupe les applications qui utilisent le même emplacement. Plume affiche les autres logiciels concernés dans la fiche et protège les résidus ambigus.

## Mettre à jour Plume

Si tu utilises la 0.7.0 ou une version antérieure, [télécharge la 0.13.0 manuellement](https://github.com/Nagaraaa/Plume/releases/tag/v0.13.0). Dès la 0.8.0, ouvre **Réglages → Mises à jour** et choisis **Vérifier maintenant**. L’option **Vérifier au démarrage** est désactivée par défaut.

Lis les nouveautés, puis choisis **Installer et relancer**. Plume vérifie la mise à jour et garde l’ancien exécutable dans le même dossier. Exporte ton rapport de suivi avant le redémarrage.

Au redémarrage, Plume résume en trois points maximum les nouveautés depuis ta version précédente. Ouvre **Historique des versions** pour voir le détail.

## Suivre une installation

Dans **Outils → Suivre une installation**, clique sur **Démarrer le suivi** avant de lancer l’installateur. Garde Plume ouvert. Une fois l’installation terminée, reviens dans **Suivi en cours** et clique sur **Comparer** pour voir les changements dans les fichiers et le registre.

![Suivi d’installation avec les changements relevés entre les deux mesures](docs/images/suivi.png)

Après la désinstallation, **Vérifier les ajouts** indique quels chemins sont encore présents, absents ou impossibles à vérifier. D’autres logiciels ont pu intervenir entre les deux relevés. Tu peux exporter la liste filtrée avant de fermer Plume.

Si le suivi repère une nouvelle application inscrite dans Windows, Plume protège les dossiers et clés relevés avant son installation. Ils restent en lecture seule dans les résultats de cette application tant que le rapport est en mémoire.

## Que faire des résidus ?

Choisis **Désinstaller** et vérifie la commande avant de confirmer. Pour créer un point de restauration au préalable, fais un clic droit sur l’application puis choisis **Options de désinstallation**. Plume affiche aussi cette étape pour un lot, une précaution particulière ou un point de restauration demandé par défaut.

Après un retrait individuel confirmé, choisis **Normal** ou **Avancé** et clique sur **Scanner**. Coche les éléments voulus dans **Fichiers et dossiers** et **Registre**, puis clique sur **Supprimer la sélection**. Vérifie les chemins et confirme.

![Dossiers et clés sélectionnés pour le retrait](docs/images/resultats-directs.png)

Les deux modes proposent les raccourcis vérifiés de ton Bureau et de ton menu Démarrer. **Restaurer** remet le raccourci à sa place sans réinstaller le logiciel.

Une clé HKLM vérifiée concerne tous les comptes Windows. Coche-la dans **Registre**, vérifie le chemin et confirme. Si Windows demande une autorisation, vérifie à nouveau le chemin dans Plume. Une annulation laisse la clé et la sélection intactes. **Restaurer** lui rend son nom d’origine. La sauvegarde reste dans la même branche du registre.

Plume peut également restaurer certains caches, dossiers de réglages et clés utilisateur avec leurs sous-clés. **Tout sélectionner** exclut les éléments à vérifier un par un, dont les clés machine et les préférences personnelles. Ne supprime pas les **éléments conservés** à la main. **Voir pourquoi** indique la raison pour chacun.

Un scan vide peut manquer un profil enregistré sous un autre nom. Plume 0.13.0 reconnaît davantage de profils, de réglages et d’entrées d’historique Windows. Le résultat dépend de la version de l’application et du contenu de son profil.

Le lien **Restaurer** ouvre **Récupération**. Pour un dossier traité par **Retirer avec Windows**, utilise la Corbeille Windows. Si tu refuses l’autorisation, tu peux **Réessayer** ou **Terminer**.

Si Windows répertorie encore l’application, laisse le choix de recherche ouvert. Plume vérifie automatiquement la dernière tentative pendant 30 minutes au maximum. **Vérifier à nouveau** lance un contrôle immédiat sans relancer le désinstalleur. Les deux recherches restent en lecture seule tant que le retrait est en attente.

Retrouve les retraits récents dans **Résidus**. Sous **Retraits à vérifier**, **Examiner** ouvre un aperçu en lecture seule. Si l’entrée a disparu, **Analyser** permet une recherche par nom. La recherche par nom seul reste en lecture seule. Les lignes verrouillées en indiquent la raison.

| Mode | Usage |
| --- | --- |
| **Normal** | Repérer les dossiers et clés de registre au nom de l’application. Les dossiers repérés en omettant le numéro de version du nom restent en lecture seule. |
| **Avancé** | Examiner les associations, les chemins éditeur/produit, les raccourcis et les références de démarrage et de compatibilité. Après un retrait confirmé, signaler en lecture seule un dossier Temp au nom exact du produit. Les copies du désinstalleur sont vérifiées séparément par SHA-256. |
| **Retrait manuel** | Déplie **Résidus → Rechercher une autre application** pour choisir un dossier ou un EXE. Seuls les dossiers de programme admissibles de ton profil peuvent être déplacés de cette façon. |
| **Examiner l’entrée orpheline** | Si le désinstalleur EXE est introuvable, ouvre la fiche de l’application. Tu peux masquer une entrée admissible de ton compte sans retirer les fichiers du programme. |

Dans les résultats détaillés de **Résidus**, le filtre **Système** regroupe les références trouvées dans les services, les pilotes et les tâches planifiées. Plume les affiche en lecture seule.

Dans cette vue, coche séparément les résidus du groupe **À vérifier**. Les dossiers d’installation vides admissibles et les dossiers vérifiés de Logi Options+ vont à la Corbeille Windows. La clé de réglages d’Options+ se restaure depuis **Récupération**. Les lignes verrouillées restent en lecture seule.

**Tout sélectionner** ne coche que les éléments ordinaires affichés. Si un filtre masque des éléments cochés, clique sur **Afficher tout** avant de continuer. La touche <kbd>F5</kbd> relance l’analyse sans relancer le désinstalleur.

![Deux résidus de Boreal Notes sélectionnés et une association protégée](docs/images/apres-retrait.png)

Pour certains produits Riot, Adobe, McAfee, Norton et Autodesk, la confirmation affiche une précaution et un lien vers le guide de l’éditeur. Plume protège les dossiers McAfee et les bibliothèques de matériaux Autodesk qu’il reconnaît.

Pour les installations reconnues de **Logi Options+**, Plume vérifie le chemin, la commande et la signature du désinstalleur Logitech avant de demander une autorisation administrateur à Windows.

<details>
<summary><strong>Autres outils</strong> · Démarrage, nettoyage et rapports</summary>

- **Identifier** une application à partir d’un fichier EXE ou d’une fenêtre.
- **Désinstaller en série** avec confirmation de chaque commande et arrêt du lot en cas d’échec ou de redémarrage demandé.
- **Réparer** les produits Windows Installer compatibles depuis la fiche de l’application.
- Suspendre des entrées du compte courant dans **Outils → Démarrage**.
- **Outils → Fichiers et caches** regroupe les fichiers temporaires, les caches de navigateurs et les raccourcis récents.
- **Outils** regroupe aussi les raccourcis Windows et l’action **Créer un point de restauration**.
- **Exporter** la sélection filtrée en CSV, texte tabulé ou HTML autonome.

![Désinstallations récentes dans Résidus](docs/images/nettoyage.png)

</details>

<sub>Captures de l’interface avec des applications, des chemins et des icônes de démonstration.</sub>

## Compiler sur Windows

Installe Node.js 24 avec npm, Rust stable pour MSVC, les outils de compilation Visual C++ et le SDK Windows. Depuis la racine du dépôt, dans PowerShell, exécute

```powershell
.\build.ps1
```

Le script installe les dépendances, lance les tests et produit `src-tauri\target\release\plume.exe`. Pour travailler sur l’interface, utilise `npm.cmd run desktop` après installation des dépendances.

[Historique](CHANGELOG.md) · [Contribuer et exécuter les tests](CONTRIBUTING.md) · [Sécurité](SECURITY.md) · [Licence MIT](LICENSE) · [Composants tiers](NOTICES.txt)
