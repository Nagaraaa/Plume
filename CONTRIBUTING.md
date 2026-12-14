# Contribuer à Plume

Propose un changement par demande de fusion. Pour un correctif, ajoute le plus petit cas de test qui reproduit le problème. Pour une modification d’interface, vérifie les thèmes clair et sombre et utilise les données de démonstration pour les captures.

Dans les deux langues, garde le libellé seul lorsqu’il suffit. Affiche les précisions au moment du choix. Par exemple, indique « Préversion » sur la version proposée. Garde les avertissements qui expliquent les conséquences d’une action.

## Environnement Windows x64

- Node.js 24 et npm, Rust stable pour la cible MSVC avec rustfmt et Clippy.
- Outils de compilation Visual C++ et SDK Windows, WebView2 et Windows PowerShell 5.1.
- Le test de lancement d’un assistant factice utilise le compilateur C# du .NET Framework 4 x64.

Dans PowerShell à la racine du dépôt, lance `.\build.ps1`. Le script utilise les verrous npm et Cargo pour les tests. Il remplace le préfixe du profil utilisateur dans les chemins de compilation Rust. Si `CARGO_TARGET_DIR` est défini, le binaire se trouve sous son sous-dossier `release`.

Pour développer, lance `npm.cmd ci` puis `npm.cmd run desktop`. Ce mode ouvre la vraie application. Utilise le scénario Chromium ci-dessous pour travailler sur les parcours avec des réponses simulées.

## Contrôles complémentaires

Après la compilation, exécute

```powershell
cargo.exe fmt --manifest-path src-tauri\Cargo.toml -- --check
cargo.exe clippy --locked --release --all-targets --manifest-path src-tauri\Cargo.toml -- -D warnings
npm.cmd ci --prefix qa
.\qa\node_modules\.bin\playwright.cmd install chromium
foreach ($scale in '1','1.25','1.5') {
    $env:PLUME_QA_SCALE = $scale
    node.exe qa\preview.cjs
    if ($LASTEXITCODE) { throw "Échec à l’échelle $scale" }
}
```

[Le scénario](qa/preview.cjs) lit `dist` et crée les captures dans `qa/output/playwright`. Les fichiers d’essai natifs se trouvent dans `src-tauri/target/qa`. Le [workflow Windows](.github/workflows/windows.yml) permet de lancer ces vérifications manuellement depuis GitHub Actions.

Certains tests Rust marqués `#[ignore]` lisent les inventaires, une référence PDF précise, les références système ou les métadonnées du suivi sur le profil réel. Le contrôle PDF suppose que l’association existe déjà. N’ajoute pas de clé pour le faire réussir. Les tests de mise à jour utilisent un dossier de publication local ou accèdent à GitHub selon le scénario.

Pour tester le suivi et la protection des réglages dans des ruches privées, exécute

```powershell
cargo.exe test --locked --release --manifest-path src-tauri\Cargo.toml isolated::private_tracked_reinstall -- --exact
```

## Diagnostic facultatif

Cette commande ouvre une fenêtre WebView2 masquée, lit les inventaires du poste et quitte sans lancer de désinstallation. Adapte le chemin si le dossier Cargo a été redéfini.

```powershell
$p = Start-Process -FilePath '.\src-tauri\target\release\plume.exe' -ArgumentList '--diagnostic' -WindowStyle Hidden -PassThru -Wait
$p.ExitCode
```

| Code | Signification |
| --- | --- |
| 0 | L’interface a reçu des lignes et les lectures demandées ont abouti |
| 3 | Inventaire vide |
| 4 | Lecture incomplète |
| 5 | Délai dépassé |

## Où intervenir

| Sujet | Fichiers |
| --- | --- |
| Catalogue et vérification après désinstallation | [inventory.rs](src-tauri/src/inventory.rs), [presence.rs](src-tauri/src/presence.rs), [store.ps1](src-tauri/src/store.ps1) |
| Limites des recherches et copies temporaires | [scope.rs](src-tauri/src/scope.rs), [manual.rs](src-tauri/src/manual.rs), [trace.rs](src-tauri/src/trace.rs) |
| Références en lecture seule | [references.rs](src-tauri/src/references.rs), [shortcuts.rs](src-tauri/src/shortcuts.rs), [associations.rs](src-tauri/src/associations.rs), [publisher.rs](src-tauri/src/publisher.rs) |
| Dossiers d’installation partagés | [shared.rs](src-tauri/src/shared.rs) |
| Quarantaine et registre | [cleanup.rs](src-tauri/src/cleanup.rs), [fingerprint.rs](src-tauri/src/fingerprint.rs), [registry.rs](src-tauri/src/registry.rs) |
| Parcours et règles de l’interface | [main.tsx](src/main.tsx), [model.ts](src/model.ts), [Findings.tsx](src/Findings.tsx) |

Garde les contrôles d’admissibilité dans le moteur Rust. Pour une nouvelle opération de modification, couvre aussi le refus, l’annulation, les destinations occupées et la restauration. Utilise des fichiers d’essai isolés. Évite les journaux, les captures de profil et les exports réels dans les contributions.

[Signaler un problème sensible](SECURITY.md)
