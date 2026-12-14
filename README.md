<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Désinstalle une application Windows et choisis ce que tu gardes.</strong><br>
  Windows x64 · Interface en français · <a href="LICENSE">MIT</a> · <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="#compiler-sur-windows"><strong>Compiler Plume 0.5.2</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases">Versions publiées</a> · <a href="docs/guide.md">Guide</a>
</p>

![Liste des applications et fiche d’Atlas Studio avec sa taille déclarée et la mesure du dossier](docs/images/detail.png)

Quand tu retires une application, ses réglages et ses caches peuvent rester sur le disque. Plume lance le désinstalleur de l’éditeur et vérifie que Windows a retiré l’entrée. Tu peux ensuite examiner les traces, garder tes réglages pour une réinstallation ou déplacer les éléments sélectionnés en quarantaine.

## Premier essai

Extrais le ZIP portable dans un dossier ou [compile Plume](#compiler-sur-windows).

1. Lance `Plume.exe` avec ton compte habituel. WebView2 et Windows PowerShell 5.1 sont requis.
2. Appuie sur <kbd>Ctrl</kbd> + <kbd>F</kbd> et ouvre la fiche d’une application.
3. Choisis **Rechercher les résidus** pour examiner les chemins sans déplacer de fichier.

> [!IMPORTANT]
> **Préversion 0.5.2 non signée.** Utilise un environnement de test pour les désinstallations. La quarantaine peut restaurer les éléments que Plume a déplacés. Elle ne peut pas annuler les actions du désinstalleur de l’éditeur.

La loupe permet de cibler un champ. Le filtre **Dossier partagé** regroupe les applications qui utilisent le même emplacement. Plume affiche les autres logiciels concernés dans la fiche et protège les résidus ambigus.

## Que faire des résidus ?

| Mode | Usage |
| --- | --- |
| **Recherche ciblée** | Repérer les dossiers et clés de registre au nom de l’application. |
| **Recherche approfondie** | Examiner les associations, les chemins éditeur/produit, les raccourcis et les références de démarrage et de compatibilité. Retrouver certaines copies temporaires du désinstalleur par SHA-256. |
| **Retrait manuel** | Choisir un dossier ou un EXE, puis vérifier les dossiers de programme et les entrées orphelines. Les fichiers d’une application protégée restent en lecture seule. |

Dans cet exemple, **Déplaçables** isole le dossier du programme. Les deux associations restent en lecture seule. La touche <kbd>F5</kbd> relance l’analyse sans relancer le désinstalleur.

![Résultats du retrait manuel de Boreal Notes avec les deux associations protégées](docs/images/apres-retrait.png)

<details>
<summary><strong>Autres outils</strong> · Démarrage, nettoyage et rapports</summary>

- **Identifier** une application à partir d’un fichier EXE ou d’une fenêtre.
- **Désinstaller en série** avec confirmation de chaque commande et arrêt du lot en cas d’échec ou de redémarrage demandé.
- **Réparer** les produits Windows Installer compatibles et suspendre des entrées de démarrage du compte courant.
- **Examiner** les fichiers temporaires, les caches de navigateurs et les raccourcis récents de Windows ou d’Office.
- **Exporter** la sélection filtrée en CSV, texte tabulé ou HTML autonome.

![Page Nettoyage avec filtres par ancienneté et par type de fichier](docs/images/nettoyage.png)

</details>

<sub>Captures de l’interface avec des applications, des chemins et des icônes de démonstration.</sub>

## Compiler sur Windows

Installe Node.js 24 avec npm, Rust stable pour MSVC, les outils de compilation Visual C++ et le SDK Windows. Depuis la racine du dépôt, dans PowerShell, exécute

```powershell
.\build.ps1
```

Le script installe les dépendances, lance les tests et produit `src-tauri\target\release\plume.exe`. Pour travailler sur l’interface, utilise `npm.cmd run desktop` après installation des dépendances.

[Historique](CHANGELOG.md) · [Contribuer et exécuter les tests](CONTRIBUTING.md) · [Sécurité](SECURITY.md) · [Licence MIT](LICENSE) · [Composants tiers](NOTICES.txt)
