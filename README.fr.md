<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Désinstalle une application Windows et choisis ce que tu gardes.</strong><br>
  Français et anglais · <a href="LICENSE">MIT</a> · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://nagaraaa.github.io/Plume/?lang=fr"><strong>Essayer la démo</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2"><strong>Télécharger 0.9.2</strong></a><br>
  Windows x64 · <strong>Préversion non signée</strong>
</p>

Dans ton navigateur, désinstalle une application fictive et restaure ses fichiers depuis la quarantaine. La démo n’accède pas à ton PC.

![Liste des applications et fiche d’Atlas Studio avec sa taille déclarée et la mesure du dossier](docs/images/detail.png)

Quand tu retires une application, ses réglages et ses caches peuvent rester sur le disque. Plume lance le désinstalleur de l’éditeur et vérifie que Windows a retiré l’entrée. Tu peux ensuite examiner les traces, garder tes réglages pour une réinstallation ou déplacer les éléments sélectionnés en quarantaine.

[Compiler Plume](#compiler-sur-windows) · [Versions publiées](https://github.com/Nagaraaa/Plume/releases) · [Guide](docs/guide.md)

## Premier essai

Mesure un dossier sans rien désinstaller. Plume nécessite WebView2 et Windows PowerShell 5.1.

1. Extrais le ZIP portable (`Plume-v0.9.2-windows-x64.zip`) puis lance `Plume.exe` avec ton compte habituel.
   Sur un nouveau profil, tu peux choisir **Passer** et revoir les quatre étapes du tutoriel dans **Réglages** ou **Quarantaine**.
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

Si tu utilises la 0.7.0 ou une version antérieure, [télécharge la 0.9.2 manuellement](https://github.com/Nagaraaa/Plume/releases/tag/v0.9.2). Dès la 0.8.0, ouvre **Réglages → Mises à jour** et choisis **Vérifier maintenant**. L’option **Vérifier au démarrage** est désactivée par défaut.

Lis les nouveautés, puis choisis **Installer et relancer**. Plume vérifie la mise à jour et garde l’ancien exécutable dans le même dossier. Exporte ton rapport de suivi avant le redémarrage.

## Suivre une installation

Dans **Suivi**, choisis **Démarrer le suivi** avant de lancer l’installateur. Garde Plume ouvert. Une fois l’installation terminée, clique sur **Comparer** pour voir les changements dans les fichiers et le registre.

![Suivi d’installation avec les changements relevés entre les deux mesures](docs/images/suivi.png)

Après la désinstallation, **Vérifier les ajouts** indique quels chemins sont encore présents, absents ou impossibles à vérifier. D’autres logiciels ont pu intervenir entre les deux relevés. Tu peux exporter la liste filtrée avant de fermer Plume.

Si le suivi repère une nouvelle application inscrite dans Windows, Plume protège les dossiers et clés relevés avant son installation. Ils restent en lecture seule dans les résultats de cette application tant que le rapport est en mémoire.

## Que faire des résidus ?

Quand tu confirmes le retrait d’une seule application, règle **Résidus après désinstallation** sur **Me demander**, **Recherche ciblée**, **Recherche approfondie** ou **Ne pas analyser**. Avec **Me demander**, tu peux choisir une recherche ou **Plus tard** une fois le retrait confirmé.

![Choix de la recherche après la désinstallation de Boreal Notes](docs/images/choix-recherche.png)

Si Windows répertorie encore l’application, les deux recherches restent en lecture seule. Tu as jusqu’à cinq minutes pour cliquer sur **Vérifier à nouveau** sans relancer le désinstalleur. Si le retrait est confirmé, Plume te redonne le choix.

Retrouve les retraits récents dans **Nettoyage → Résidus d’applications**. Après avoir relancé Plume, vérifie chaque chemin lors des recherches par nom. Sous **Désinstallations non confirmées**, choisis **Examiner** pour revoir les applications correspondantes en lecture seule.

| Mode | Usage |
| --- | --- |
| **Recherche ciblée** | Repérer les dossiers et clés de registre au nom de l’application. Les dossiers repérés en omettant le numéro de version du nom restent en lecture seule. |
| **Recherche approfondie** | Examiner les associations, les chemins éditeur/produit, les raccourcis et les références de démarrage et de compatibilité. Retrouver certaines copies temporaires du désinstalleur par SHA-256. |
| **Retrait manuel** | Dans **Résidus d’applications**, choisis un dossier ou un EXE. Seuls les dossiers de programme admissibles de ton profil peuvent être déplacés de cette façon. |
| **Examiner l’entrée orpheline** | Si le désinstalleur EXE est introuvable, ouvre la fiche de l’application. Tu peux masquer une entrée admissible de ton compte sans retirer les fichiers du programme. |

En recherche approfondie, le filtre **Système** regroupe les références trouvées dans les services, les pilotes et les tâches planifiées. Plume les affiche en lecture seule.

Ici, Windows ne liste plus Boreal Notes. **Déplaçables** isole le dossier du programme. Les deux associations restent en lecture seule. La touche <kbd>F5</kbd> relance l’analyse sans relancer le désinstalleur.

![Résultats du retrait manuel de Boreal Notes avec les deux associations protégées](docs/images/apres-retrait.png)

Pour certains produits Riot, Adobe, McAfee, Norton et Autodesk, la confirmation affiche une précaution et un lien vers le guide de l’éditeur. Plume protège les dossiers McAfee et les bibliothèques de matériaux Autodesk qu’il reconnaît.

<details>
<summary><strong>Autres outils</strong> · Démarrage, nettoyage et rapports</summary>

- **Identifier** une application à partir d’un fichier EXE ou d’une fenêtre.
- **Désinstaller en série** avec confirmation de chaque commande et arrêt du lot en cas d’échec ou de redémarrage demandé.
- **Réparer** les produits Windows Installer compatibles et suspendre des entrées de démarrage du compte courant.
- **Nettoyage → Fichiers et caches** regroupe les fichiers temporaires, les caches de navigateurs et les raccourcis récents.
- **Outils Windows** regroupe les raccourcis système et l’action **Créer un point de restauration**.
- **Exporter** la sélection filtrée en CSV, texte tabulé ou HTML autonome.

![Recherche manuelle et désinstallations récentes dans Nettoyage](docs/images/nettoyage.png)

</details>

<sub>Captures de l’interface avec des applications, des chemins et des icônes de démonstration.</sub>

## Compiler sur Windows

Installe Node.js 24 avec npm, Rust stable pour MSVC, les outils de compilation Visual C++ et le SDK Windows. Depuis la racine du dépôt, dans PowerShell, exécute

```powershell
.\build.ps1
```

Le script installe les dépendances, lance les tests et produit `src-tauri\target\release\plume.exe`. Pour travailler sur l’interface, utilise `npm.cmd run desktop` après installation des dépendances.

[Historique](CHANGELOG.md) · [Contribuer et exécuter les tests](CONTRIBUTING.md) · [Sécurité](SECURITY.md) · [Licence MIT](LICENSE) · [Composants tiers](NOTICES.txt)
