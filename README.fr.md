<p align="center">
  <img src="art/icon.svg" width="72" alt="">
</p>

<h1 align="center">Plume</h1>

<p align="center">
  <strong>Désinstalle une application Windows et choisis ce que tu gardes.</strong><br>
  Portable · Windows x64 · Français et anglais · <a href="LICENSE">MIT</a> · <a href="README.md">English</a>
</p>

<p align="center">
  <a href="https://github.com/Nagaraaa/Plume/releases/tag/v0.15.0"><strong>Télécharger la 0.15.0</strong></a> · <a href="https://nagaraaa.github.io/Plume/?lang=fr"><strong>Essayer la démo</strong></a> · <a href="#compiler-sur-windows">Compiler Plume</a>
</p>

Plume lance le désinstalleur de l’éditeur, puis recherche les fichiers, raccourcis et entrées de registre restants. Tu peux examiner chaque résultat, garder tes réglages pour une réinstallation et retirer uniquement les éléments de ton choix.

![Sélection de dossiers et d’entrées du registre après une désinstallation](docs/images/resultats-directs.png)

## Lancer Plume

Télécharge `Plume.exe` ou extrais le [ZIP portable](https://github.com/Nagaraaa/Plume/releases/download/v0.15.0/Plume-v0.15.0-windows-x64.zip). Lance l’EXE avec ton compte habituel. Plume nécessite WebView2 et Windows PowerShell 5.1.

**La 0.15.0 est une préversion sans signature Windows Authenticode.** Pour les mises à jour intégrées, Plume vérifie le manifeste signé et l’EXE téléchargé. [Sécurité et signalement](SECURITY.md)

1. Choisis une application, clique sur **Désinstaller** et suis les étapes du désinstalleur de l’éditeur.
2. Choisis **Normal** ou **Avancé**, puis **Scanner**. Si le mode Normal ne propose rien à retirer, clique sur **Scanner en mode avancé**.
3. Coche les fichiers et entrées de registre à retirer, clique sur **Supprimer la sélection** et confirme les chemins.

**Récupération → Restaurer** permet de récupérer les éléments pris en charge par Plume. Restaure les historiques avant de réinstaller l’application. Cette action n’annule pas la désinstallation de l’éditeur. Les dossiers retirés avec **Retirer avec Windows** vont dans la Corbeille. Laisse les éléments verrouillés en place.

## Compiler sur Windows

Installe Node.js 24 avec npm, Rust stable pour MSVC, les outils de compilation Visual C++ et le SDK Windows. Exécute cette commande dans PowerShell à la racine du dépôt.

```powershell
.\build.ps1
```

Le script installe les dépendances, lance les tests et produit par défaut `src-tauri\target\release\plume.exe`.

[Guide](docs/guide.md) · [Contribuer](CONTRIBUTING.md) · [Historique](CHANGELOG.md) · [Composants tiers](NOTICES.txt)
