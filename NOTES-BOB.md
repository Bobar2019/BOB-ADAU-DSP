# NOTES-BOB — BOB-ADAU-DSP

Notes personnelles de développement (fichier non suivi par Git, à ne pas confondre avec du code du projet).

## État actuel

| Élément | Valeur |
|---|---|
| Projet | copie modifiée de `adau-editor` (v0.1.0), renommée BOB-ADAU-DSP |
| Workspace | `/Users/bob/Documents/PlatformIO/Projects/BOB-ADAU-DSP` |
| Branche courante | `bob/dev` (depuis `main`) |
| Commit de tête | `3b9be8f` — chore: ignore .DS_Store et retire les fichiers de l'index |
| Commit de base | `2e26bb5` (`main`) — État de base BOB-ADAU-DSP (import de adau-editor v0.1.0) |
| Dépôt Git | initialisé le 2026-12-24 (`git init -b main`, identité **locale** Bob \<bob@local\>) |
| Hooks | actifs : `core.hooksPath = .githooks` (pre-commit = rustfmt, pre-push = fmt + clippy) |
| Toolchain | rustc/cargo **1.100.1** via rustup (`~/.cargo/bin`), rustfmt 1.11.0, clippy 0.1.100 |
| MSRV du projet | `rust-version = "1.95"` (contrainte dure, pas documentaire) |
| Build | `cargo check --workspace` OK (0 warning) ; `cargo build --release -p adau-editor` OK le **2026-12-24 13:29** (0 warning) |
| Machine | macOS 14.8.9 (Sonoma), arm64, Xcode CLT `/Library/Developer/CommandLineTools` |

### Outils / PATH

- `~/.zshenv` ne fait plus rien pour Rust ; le chargement rustup est **en fin de `~/.zprofile`**
  (`. "$HOME/.cargo/env"`), après `brew shellenv`, pour que `~/.cargo/bin` précède `/opt/homebrew/bin`.
- **⚠️ Homebrew rust 1.94.1 toujours installé** (`/opt/homebrew/bin/rustc`) : masqué par le PATH.
  À désinstaller plus tard, uniquement sur accord explicite : `brew uninstall rust`.
- Dans un shell/login neuf : `which cargo` → `/Users/bob/.cargo/bin/cargo` (vérifié).

## Binaire et lancement

- Binaire release : `target/release/adau-editor` (≈ 18 Mo, Mach-O 64-bit arm64, adhoc linker-signed).
- Lancer depuis la racine du workspace :

```sh
cargo run --release -p adau-editor
# ou directement :
./target/release/adau-editor
# ouvrir un projet au démarrage (1er argument = chemin d'un .adauproj ou .dspproj) :
./target/release/adau-editor examples/active_crossover_2way.adauproj
```

- Rebuild rapide pendant le dev : `cargo run --profile fast -p adau-editor`.
- Signature macOS : binaire non signé (Developer ID absent), `spctl` le rejette ; sans quarantaine
  il se lance normalement depuis le terminal. La commande du README,
  `xattr -dr com.apple.quarantine adau-editor.app`, ne concerne que l'archive `.app` de release
  téléchargée (pas le binaire compilé localement, qui n'a que `com.apple.provenance`).
- Config persistée à l'exécution : `~/.config/adau-editor/` (XDG_CONFIG_HOME, sinon `$HOME/.config`) :
  `favorites.txt`, `ui.txt`, `hardware.txt`, `recent.txt`, `connection.txt`.

## Commandes utiles

```sh
cargo build --release -p adau-editor                 # build release (le seul profil avec LTO)
cargo check --workspace                             # vérif rapide de tout le workspace
cargo test --workspace                              # tests (oracles ignorés sans dépôt privé adau-editor-re)
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check                          # ou `cargo fmt --all` pour formater
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

git status && git log --oneline -3
git switch bob/dev
```

(Utiliser `~/.cargo/bin/cargo` explicitement dans un shell dont le PATH n'a pas encore été rechargé.)

## Renommage : choix « superficiel » vs « complet »

Décision retenue (2026-12-24, chantier `bob/rename`) : **renommage superficiel** — seul ce que
l'utilisateur voit passe à « BOB-ADAU-DSP » : titre de fenêtre, About, `with_app_id`, préfixe
console `eprintln!`, messages/tooltips qui citent le nom du programme, et `[[bin]] name` du
binaire (`bob-adau-dsp` dans `target/release/`).

Restent **volontairement** `adau-editor` (compatibilité) : `FORMAT_MAGIC = "adau-editor-project"`
(`project.rs:17`), dossier de config `~/.config/adau-editor/` (`settings.rs:217,224`),
`FRAGMENT_PREFIX = "adau-editor-fragment:"` (`edit.rs:32`), magic/MIME de packaging, les chemins
`adau-editor-test-…` des tests, et le dépôt privé `adau-editor-re`. Le paquet Cargo s'appelle
toujours `adau-editor` (le `[[bin]]` seul est renommé) pour ne pas casser `cargo run -p adau-editor`
et les workflows. Décision explicite : le nom du paquet n'est **pas** renommé — cohérence interne
préservée (docs, workflows, commandes `-p adau-editor`), le gain utilisateur étant assuré par le
nom du binaire `bob-adau-dsp`.

→ À revoir plus tard si on veut un renommage complet (avec migration des fichiers `.adauproj`
existants et des préférences utilisateur, changement du MIME, du nom de paquet et des docs).

## Notes de lecture

- Fichiers générés, à ne jamais éditer à la main : `engine/templates/*.ir`,
  `engine/src/catalog_{data,names,pins,repeat,grown}.rs`, `engine/data/*.bin|json|txt`,
  `docs/internals/PARAM-SEMANTICS.md` (générateurs dans le dépôt RE privé).
- CLI : seul le 1er argument est traité (= fichier projet à ouvrir) ; `--usbi-driver ...` est un
  helper interne Windows (relance élevée), sans effet sur macOS.
