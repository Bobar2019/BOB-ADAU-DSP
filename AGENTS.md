# AGENTS.md — BOB-ADAU-DSP

Les règles de travail complètes sont dans [`.qoder/rules/bob-adau-dsp-workflow.md`](.qoder/rules/bob-adau-dsp-workflow.md). En résumé :

- Après chaque modification de code, vérifier les deux cibles :
  - `cargo check --workspace` (natif macOS)
  - `cargo check --target wasm32-unknown-unknown -p adau-editor` (WebAssembly)
- Ne jamais commiter `target/`, `dist/`, `.app` ou `.dmg`.
- Sur demande « publier », « déployer » ou « mettre à jour » :
  1. Reconstruire et installer l'app Mac locale : `./packaging/macos/build_bob_app.sh`.
  2. Commiter et pousser sur `main` (redéploie automatiquement la WebApp sur GitHub Pages).
  3. Demander uniquement s'il faut aussi poser un tag `vX.Y.Z` pour régénérer la Release `.dmg` macOS sur GitHub.
