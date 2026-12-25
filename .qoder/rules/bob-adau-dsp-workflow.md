---
trigger: always_on
description: BOB-ADAU-DSP — vérifications natif + WASM, fichiers à ne jamais commiter, workflow « publier / déployer / mettre à jour »
---

# BOB-ADAU-DSP — règles de travail

## Vérifications après toute modification de code

Après chaque modification de code (Rust, `Cargo.toml`, etc.), vérifier systématiquement les DEUX cibles, sans exception :

1. Natif macOS : `cargo check --workspace`
2. Web (WebAssembly) : `cargo check --target wasm32-unknown-unknown -p adau-editor`

Les deux doivent passer sans erreur. Le portage web partage le même code que le natif : isoler le code desktop-only avec `#[cfg(...)]` plutôt que de dupliquer des fichiers.

## Fichiers à ne jamais commiter

Ne jamais commiter :

- `target/` (et `**/target/`)
- `dist/` (sortie Trunk)
- `*.app` (bundle macOS)
- `*.dmg` (image disque macOS et `*.dmg.sha256`)

## Sur demande « publier », « déployer » ou « mettre à jour »

Quand l'utilisateur demande de « publier », « déployer » ou « mettre à jour » le projet :

1. Reconstruire et installer l'application Mac locale : `./packaging/macos/build_bob_app.sh`
2. Commiter et pousser sur `main` — ce qui redéploie automatiquement la WebApp sur GitHub Pages (workflow `.github/workflows/deploy-webapp.yml`).
3. Demander uniquement s'il faut aussi poser un nouveau tag `vX.Y.Z` — un tag déclenche `.github/workflows/release-macos.yml` qui régénère la Release `.dmg` macOS sur GitHub.

## Repères du dépôt

- WebApp : `index.html` + `Trunk.toml` à la racine ; build `trunk build --release --public-url /BOB-ADAU-DSP/` vers `dist/`.
- Point d'entrée web : `editor/src/main.rs` (`eframe::WebRunner` sur `<canvas id="bob_adau_dsp_canvas">`).
- Accès fichiers navigateur : `editor/src/web_files.rs` (upload `<input type="file">`, téléchargement Blob).
- USBi, TCP, simulation et audio natif : desktop uniquement, remplacés par des messages clairs côté web.
