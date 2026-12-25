# AGENTS.md — BOB-ADAU-DSP

Les règles de travail complètes sont dans [`.qoder/rules/bob-adau-dsp-workflow.md`](.qoder/rules/bob-adau-dsp-workflow.md). En résumé :

- Après chaque modification de code, vérifier les deux cibles :
  - `cargo check --workspace` (natif macOS)
  - `cargo check --target wasm32-unknown-unknown -p adau-editor` (WebAssembly)
- Ne jamais commiter `target/`, `dist/`, `.app` ou `.dmg`.
- Sur demande « publier », « déployer » ou « mettre à jour » :
  1. Reconstruire et installer l'app Mac locale : `./packaging/macos/build_bob_app.sh`.
  2. Commiter et pousser sur `main` (redéploie automatiquement la WebApp sur GitHub Pages).
  3. Ne pas toucher à la version ni créer de tag ; proposer simplement de sortir la release `vX.Y.(Z+1)`.
- Sur demande de release / de tag (ou « oui » à la proposition de tag) — incrément SemVer automatique :
  1. Lire la version actuelle dans `Cargo.toml` (vérifier si `editor/Cargo.toml` et `engine/Cargo.toml` héritent de `version.workspace = true` ou ont leur propre `version`).
  2. Incrémenter `patch` par défaut (`0.1.0` -> `0.1.1`), sauf `minor` (`0.2.0`), `major` (`1.0.0`) ou version exacte demandée.
  3. Vérifier que `vX.Y.Z` n'existe ni en local (`git tag -l`) ni sur `origin` (`git ls-remote --tags origin`).
  4. Mettre à jour le(s) `Cargo.toml` puis `Cargo.lock` (`cargo check --workspace`).
  5. Vérifier : `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo check --target wasm32-unknown-unknown -p adau-editor`, `cargo doc --workspace --no-deps`.
  6. Reconstruire l'app locale `./packaging/macos/build_bob_app.sh`.
  7. Commiter `chore(release): vX.Y.Z`, pousser `main`, puis créer et pousser le tag annoté (`git tag -a vX.Y.Z -m "BOB-ADAU-DSP vX.Y.Z"` ; `git push origin vX.Y.Z`).
