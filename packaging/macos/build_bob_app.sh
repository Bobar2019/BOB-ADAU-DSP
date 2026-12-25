#!/usr/bin/env bash
# Build, ad-hoc sign, install and package the macOS app BOB-ADAU-DSP.
#
#   packaging/macos/build_bob_app.sh             build + install in /Applications + .dmg
#   packaging/macos/build_bob_app.sh --dmg-only  build + .dmg, leave /Applications untouched
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$REPO_ROOT"

DMG_ONLY=0
for arg in "$@"; do
  case "$arg" in
    --dmg-only) DMG_ONLY=1 ;;
    -h|--help)
      echo "Usage: $0 [--dmg-only]"
      exit 0
      ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

APP_NAME="BOB-ADAU-DSP"
BUNDLE_ID="com.bob.adau-dsp"
OUT_DIR="$REPO_ROOT/target/macos"
APP="$OUT_DIR/$APP_NAME.app"
DMG_STAGING="$OUT_DIR/dmg_staging"
ARCH="$(uname -m)"

# Version read from Cargo.toml (editor package, else workspace), defaulting to 1.0.0.
cargo_version() {
  local file="$1"
  [[ -f "$file" ]] || return 0
  awk -F'"' '/^version[[:space:]]*=/{print $2; exit}' "$file"
}
VERSION="$(cargo_version "$REPO_ROOT/editor/Cargo.toml")"
if [[ -z "$VERSION" ]]; then
  VERSION="$(cargo_version "$REPO_ROOT/Cargo.toml")"
fi
VERSION="${VERSION:-1.0.0}"

# Release binary name: the editor package's [[bin]] (adau-editor, or bob-adau-dsp).
BIN_NAME="$(awk '
  /^\[\[bin\]\]/ { in_bin = 1; next }
  /^\[/ { in_bin = 0 }
  in_bin && /^name[[:space:]]*=/ {
    gsub(/["[:space:]]/, "", $3)
    print $3
    exit
  }
' "$REPO_ROOT/editor/Cargo.toml")"
BIN_NAME="${BIN_NAME:-adau-editor}"
BIN="$REPO_ROOT/target/release/$BIN_NAME"

DMG="$OUT_DIR/$APP_NAME-${VERSION}-${ARCH}.dmg"

echo "==> Cleaning previous macOS artifacts in target/macos/"
rm -rf "$APP" "$DMG_STAGING"
rm -f "$OUT_DIR/$APP_NAME"-*.dmg "$OUT_DIR/$APP_NAME"-*.dmg.sha256
mkdir -p "$OUT_DIR"

echo "==> Building release binary (cargo build --release -p adau-editor)"
cargo build --release -p adau-editor
if [[ ! -x "$BIN" ]]; then
  echo "Error: release binary not found at $BIN" >&2
  exit 1
fi

echo "==> Creating $APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/$APP_NAME"
chmod +x "$APP/Contents/MacOS/$APP_NAME"

# AppIcon.icns from packaging/adau-editor.svg (rsvg-convert or qlmanage → sips → iconutil).
# Best effort: a failed conversion never stops the packaging.
make_icns() {
  local svg="$1" out="$2"
  local staging="$OUT_DIR/icon_staging"
  local source_png="$staging/source.png"
  local iconset="$staging/AppIcon.iconset"
  rm -rf "$staging"
  mkdir -p "$iconset"

  if [[ -f "$svg" ]]; then
    if command -v rsvg-convert >/dev/null 2>&1; then
      rsvg-convert -w 1024 -h 1024 "$svg" -o "$source_png" || return 1
    else
      mkdir -p "$staging/ql"
      qlmanage -t -s 1024 -o "$staging/ql" "$svg" >/dev/null 2>&1 || return 1
      local rendered="$staging/ql/$(basename "$svg").png"
      [[ -s "$rendered" ]] || return 1
      cp "$rendered" "$source_png"
    fi
  fi
  # Last resort if the SVG could not be rasterised: the editor's bundled PNG icon.
  if [[ ! -s "$source_png" && -f "$REPO_ROOT/editor/assets/icon.png" ]]; then
    cp "$REPO_ROOT/editor/assets/icon.png" "$source_png"
  fi
  [[ -s "$source_png" ]] || return 1

  local entry name px
  for entry in \
    16x16:16 16x16@2x:32 32x32:32 32x32@2x:64 \
    128x128:128 128x128@2x:256 256x256:256 256x256@2x:512 \
    512x512:512 512x512@2x:1024; do
    name="${entry%%:*}"
    px="${entry##*:}"
    sips -z "$px" "$px" "$source_png" --out "$iconset/icon_${name}.png" >/dev/null 2>&1 || return 1
  done
  iconutil -c icns "$iconset" -o "$out"
}

echo "==> Generating AppIcon.icns from packaging/adau-editor.svg"
ICON_FILE="$APP/Contents/Resources/AppIcon.icns"
if make_icns "$REPO_ROOT/packaging/adau-editor.svg" "$ICON_FILE"; then
  echo "    AppIcon.icns created"
else
  echo "    WARNING: could not generate AppIcon.icns; continuing without an icon" >&2
  rm -f "$ICON_FILE"
fi
rm -rf "$OUT_DIR/icon_staging"

echo "==> Writing Contents/Info.plist"
PLIST="$APP/Contents/Info.plist"
ICON_KEY=""
if [[ -f "$ICON_FILE" ]]; then
  ICON_KEY="	<key>CFBundleIconFile</key>
	<string>AppIcon</string>"
fi
cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleDevelopmentRegion</key>
	<string>en</string>
	<key>CFBundleDisplayName</key>
	<string>${APP_NAME}</string>
	<key>CFBundleName</key>
	<string>${APP_NAME}</string>
	<key>CFBundleExecutable</key>
	<string>${APP_NAME}</string>
	<key>CFBundleIdentifier</key>
	<string>${BUNDLE_ID}</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>${VERSION}</string>
	<key>CFBundleVersion</key>
	<string>${VERSION}</string>
	<key>LSMinimumSystemVersion</key>
	<string>11.0</string>
	<key>NSHighResolutionCapable</key>
	<true/>
	<key>NSMicrophoneUsageDescription</key>
	<string>Simulation mode can feed the computer's audio input through the simulated DSP.</string>
${ICON_KEY}
	<key>CFBundleDocumentTypes</key>
	<array>
		<dict>
			<key>CFBundleTypeName</key>
			<string>BOB-ADAU-DSP Project</string>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
			<key>LSHandlerRank</key>
			<string>Owner</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>${BUNDLE_ID}.adauproj</string>
			</array>
		</dict>
		<dict>
			<key>CFBundleTypeName</key>
			<string>SigmaStudio Project</string>
			<key>CFBundleTypeRole</key>
			<string>Editor</string>
			<key>LSHandlerRank</key>
			<string>Alternate</string>
			<key>LSItemContentTypes</key>
			<array>
				<string>com.analog.sigmastudio.dspproj</string>
			</array>
		</dict>
	</array>
	<key>UTExportedTypeDeclarations</key>
	<array>
		<dict>
			<key>UTTypeIdentifier</key>
			<string>${BUNDLE_ID}.adauproj</string>
			<key>UTTypeDescription</key>
			<string>BOB-ADAU-DSP Project</string>
			<key>UTTypeConformsTo</key>
			<array>
				<string>public.data</string>
			</array>
			<key>UTTypeTagSpecification</key>
			<dict>
				<key>public.filename-extension</key>
				<array>
					<string>adauproj</string>
				</array>
			</dict>
		</dict>
	</array>
	<key>UTImportedTypeDeclarations</key>
	<array>
		<dict>
			<key>UTTypeIdentifier</key>
			<string>com.analog.sigmastudio.dspproj</string>
			<key>UTTypeDescription</key>
			<string>SigmaStudio Project</string>
			<key>UTTypeConformsTo</key>
			<array>
				<string>public.xml</string>
			</array>
			<key>UTTypeTagSpecification</key>
			<dict>
				<key>public.filename-extension</key>
				<array>
					<string>dspproj</string>
				</array>
			</dict>
		</dict>
	</array>
</dict>
</plist>
EOF
plutil -lint "$PLIST"

echo "==> Signing bundle (ad-hoc)"
codesign --force --deep --sign - "$APP"
codesign -v --deep --strict "$APP"

echo "==> Creating disk image entry in target/macos/dmg_staging"
rm -rf "$DMG_STAGING"
mkdir -p "$DMG_STAGING"
cp -R "$APP" "$DMG_STAGING/$APP_NAME.app"
ln -s /Applications "$DMG_STAGING/Applications"

echo "==> Building $DMG"
hdiutil create -volname "$APP_NAME" -srcfolder "$DMG_STAGING" -ov -format UDZO "$DMG"
(cd "$OUT_DIR" && shasum -a 256 "$(basename "$DMG")") > "$DMG.sha256"
rm -rf "$DMG_STAGING"

if [[ "$DMG_ONLY" -eq 0 ]]; then
  echo "==> Installing into /Applications/$APP_NAME.app"
  rm -rf "/Applications/$APP_NAME.app"
  cp -R "$APP" "/Applications/$APP_NAME.app"
  xattr -dr com.apple.quarantine "/Applications/$APP_NAME.app" || true
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "/Applications/$APP_NAME.app"
else
  echo "==> --dmg-only: /Applications/$APP_NAME.app left untouched"
fi

DMG_SIZE="$(du -h "$DMG" | awk '{print $1}')"
SHA256="$(awk '{print $1}' "$DMG.sha256")"
echo
echo "Disk image : $DMG"
echo "Size       : $DMG_SIZE"
echo "SHA-256    : $SHA256"
echo "SHA file   : $DMG.sha256"
if [[ "$DMG_ONLY" -eq 0 ]]; then
  echo "Installed  : /Applications/$APP_NAME.app"
fi
echo "Done: $APP_NAME $VERSION ($ARCH) built, signed and packaged."
