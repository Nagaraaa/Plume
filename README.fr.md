<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Désinstalle une application Windows et choisis ce que tu gardes.</strong><br>
  Windows x64 · Portable · <a href="LICENSE">Open source (MIT)</a> · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume.exe"><strong>Télécharger Plume.exe</strong></a> · <a href="https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume-v0.15.0-windows-x64.zip">ZIP portable</a> · <a href="https://nagaraaa.github.io/Plume/?lang=fr">Essayer la démo</a> · <a href="#compiler-sur-windows">Compiler Plume</a>
</p>

Après la désinstallation, Plume réunit les fichiers, raccourcis et entrées de registre retrouvés dans une seule liste. Tu peux ainsi retirer le cache et garder tes réglages pour une prochaine installation.

![Plume en thème sombre avec seul le cache de Boreal Notes coché](docs/images/resultats-directs.png)

## Premiers pas

Lance `Plume.exe` directement ou extrais d’abord le ZIP. Plume nécessite WebView2 et Windows PowerShell 5.1.

1. Sélectionne une ou plusieurs applications, clique sur **Désinstaller** et suis les instructions de l’éditeur.
2. Choisis **Normal** ou **Avancé**, puis **Scanner**. Si le mode Normal ne propose rien à retirer, clique sur **Scanner en mode avancé**.
3. Coche les éléments à retirer, clique sur **Supprimer la sélection** et confirme les chemins. Clique sur **Voir pourquoi** pour savoir quels éléments laisser en place.

Tant que Plume reste ouvert, tu peux reprendre une désinstallation récente depuis **Résidus**.

## Restaurer un élément

Ouvre **Récupération**, sélectionne les éléments et clique sur **Restaurer**. Restaure les historiques avant de réinstaller l’application. Pour les dossiers retirés avec **Retirer avec Windows**, utilise la Corbeille.

La récupération couvre uniquement les éléments sauvegardés par Plume. Elle ne permet pas d’annuler les modifications du désinstalleur de l’éditeur.

## Libérer l’espace

Un élément retiré par Plume va en quarantaine et occupe toujours de l’espace. Dans **Récupération**, sélectionne-le et clique sur **Supprimer définitivement**. Ni Plume ni la Corbeille ne pourront ensuite le restaurer. Les entrées de registre, raccourcis, dossiers protégés et anciennes sauvegardes sans empreinte peuvent uniquement être restaurés.

## Mises à jour

Ouvre **Réglages → Mises à jour → Vérifier maintenant**. Consulte les nouveautés, puis choisis **Installer et relancer**.

[Plume 0.15.0](https://github.com/Nagaraaa/Plume/releases/tag/v0.15.0) est une préversion. L’EXE ne porte pas de signature Authenticode. Plume vérifie les mises à jour intégrées à l’aide d’un manifeste signé. [Sécurité et signalement](SECURITY.md)

## Compiler sur Windows

Installe Node.js 24 avec npm, Rust stable pour MSVC, les outils de compilation Visual C++ et le SDK Windows. Exécute cette commande dans PowerShell à la racine du dépôt.

```powershell
.\build.ps1
```

Le script installe les dépendances, lance les tests et produit par défaut `src-tauri\target\release\plume.exe`.

[Guide](docs/guide.md) · [Contribuer](CONTRIBUTING.md) · [Historique](CHANGELOG.md) · [Composants tiers](NOTICES.txt)
