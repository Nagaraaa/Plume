# Historique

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
