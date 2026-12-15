# Cru — Crunchyroll Desktop

Client de bureau non officiel avec interface dessinée nativement en Rust avec egui. Aucun HTML, CSS ou JavaScript n’est utilisé pour l’interface de l’application. Le site Crunchyroll s’ouvre dans une fenêtre WebView dédiée, basée sur le moteur web du système (WebView2 sous Windows).

## Fonctionnalités

- Accueil et navigation entre sections construits en egui.
- Réglages pour l’adresse d’accueil et la liste blanche de domaines.
- Reprise de la dernière URL autorisée, sauvegardée dans le dossier de données utilisateur.
- Fenêtre Crunchyroll séparée, avec contrôle des navigations et fenêtres secondaires.

## Compilation sous Windows

Installez Rust via rustup et le runtime WebView2 Evergreen. Puis :

```powershell
cargo run --release
```

Le binaire est créé par `cargo build --release`. La configuration de développement est dans `config.json`.

## Limites

Le client utilise WebView2 et n’intègre pas le runtime Widevine signé CastLabs de l’ancienne version Electron. La lecture de contenus protégés dépend donc des capacités du moteur web installé et peut ne pas fonctionner. L’interface de l’application est native ; le contenu Crunchyroll reste une page web.
