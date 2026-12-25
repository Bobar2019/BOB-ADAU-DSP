---
trigger: always_on
description: BOB-ADAU-DSP — vérifications natif + WASM, fichiers à ne jamais commiter, workflow « publier / déployer / mettre à jour » et release SemVer (tag Git)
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
3. Ne pas toucher à la version ni créer de tag dans cette étape. Proposer simplement à l'utilisateur de sortir la release `vX.Y.(Z+1)` (patch suivant) s'il le souhaite ; s'il répond « oui » ou demande une release / un tag, appliquer la procédure ci-dessous.

## Sur demande de release / de tag (ou réponse « oui » à la proposition de tag)

Quand l'utilisateur demande une nouvelle release / un nouveau tag, ou répond « oui » à la proposition de tag après « publier » / « déployer », automatiser l'incrément SemVer :

1. Lire la version actuelle dans `Cargo.toml` et vérifier si `editor/Cargo.toml` et `engine/Cargo.toml` héritent de `version.workspace = true` ou ont leur propre champ `version` (dans ce dépôt, le `Cargo.toml` racine est un workspace virtuel et chaque crate porte son propre `version = "x.y.z"`).
2. Incrémenter selon SemVer : `patch` par défaut (`0.1.0` -> `0.1.1`), sauf si l'utilisateur précise `minor` (`0.2.0`), `major` (`1.0.0`) ou une version exacte.
3. Vérifier que le tag cible `vX.Y.Z` n'existe ni en local (`git tag -l vX.Y.Z`) ni sur `origin` (`git ls-remote --tags origin vX.Y.Z`).
4. Mettre à jour le numéro de version de façon cohérente dans le(s) `Cargo.toml` concerné(s), puis mettre à jour `Cargo.lock` (via `cargo check --workspace`).
5. Exécuter les vérifications avant commit :
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo check --target wasm32-unknown-unknown -p adau-editor`
   - `cargo doc --workspace --no-deps`
6. Reconstruire l'application locale `./packaging/macos/build_bob_app.sh` pour que `BOB-ADAU-DSP.app` embarque la nouvelle version.
7. Commiter la montée de version (`chore(release): vX.Y.Z`), pousser `main`, puis créer et pousser le tag annoté (`git tag -a vX.Y.Z -m "BOB-ADAU-DSP vX.Y.Z"` et `git push origin vX.Y.Z`) — le tag déclenche `.github/workflows/release-macos.yml` qui régénère la Release `.dmg` macOS sur GitHub.

Distinction à garder : un simple « publier » sans demande de tag pousse sur `main` (mise à jour WebApp + app Mac locale) sans toucher à la version ni créer de tag, et propose seulement à l'utilisateur s'il veut sortir la release `vX.Y.(Z+1)`.

## Repères du dépôt

- WebApp : `index.html` + `Trunk.toml` à la racine ; build `trunk build --release --public-url /BOB-ADAU-DSP/` vers `dist/`.
- Point d'entrée web : `editor/src/main.rs` (`eframe::WebRunner` sur `<canvas id="bob_adau_dsp_canvas">`).
- Accès fichiers navigateur : `editor/src/web_files.rs` (upload `<input type="file">`, téléchargement Blob).
- USBi, TCP, simulation et audio natif : desktop uniquement, remplacés par des messages clairs côté web.
