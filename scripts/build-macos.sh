#!/usr/bin/env bash
#  Mistly Launcher · https://mistly.cc
#  Code : https://github.com/Mistly-MC/Mistly-Launcher
#  Discord : https://discord.mistly.cc
#  Contact : hi@mistly.cc
#  Misty License 1.0 : free to use, modify and share, not to sell (LICENSE.txt)
#
# Prépare la version macOS de Mistly, pour les puces Apple et Intel (un seul exe « universel ») :
#   publish/Misty-<version>-macos-universal.dmg      à télécharger (glisser dans Applications)
#   publish/Misty-<version>-macos-universal.tar.gz   mise à jour automatique
#
# L'archive contient « Misty-<version>/Mistly Launcher.app » (voir
# crates/misty-core/src/systeme/update.rs). La version est lue dans Cargo.toml à la racine.
#
# À lancer sur un Mac (macOS 11 ou plus) avec les outils de Xcode (xcode-select --install) et :
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
#
# Sans argument, tout est fait d'un coup. Sur GitHub, les deux puces sont compilées en même temps sur
# deux Mac, puis assemblées (deux fois moins d'attente) :
#   build-macos.sh compiler aarch64-apple-darwin     un seul exe, dans target/
#   build-macos.sh assembler <dossier>               l'application, avec les exe déjà compilés de
#                                                    <dossier>/Misty-<cible>
#
# Signature : « ad hoc » par défaut (les puces Apple refusent un exe sans aucune signature). Avec un
# certificat « Developer ID Application » dans le trousseau, mettre son nom dans CODESIGN_IDENTITY.
set -euo pipefail

racine="$(cd "$(dirname "$0")/.." && pwd)"
version="$(grep -m1 -E '^version = "' "$racine/Cargo.toml" | sed -E 's/^version = "([^"]+)".*/\1/')"
[ -n "$version" ] || { echo "Version introuvable dans Cargo.toml" >&2; exit 1; }
echo "Misty $version (macOS)"

cd "$racine"
# macOS 11 : la première version des puces Apple
export MACOSX_DEPLOYMENT_TARGET=11.0
cible="${CARGO_TARGET_DIR:-target}"
compiler() { cargo build --release -p misty --target "$1"; }
case "${1:-tout}" in
  tout)
    compiler aarch64-apple-darwin
    compiler x86_64-apple-darwin
    exe_arm="$cible/aarch64-apple-darwin/release/Misty"
    exe_intel="$cible/x86_64-apple-darwin/release/Misty"
    ;;
  compiler)
    compiler "${2:?cible manquante}"
    exit 0
    ;;
  assembler)
    exe_arm="${2:?dossier manquant}/Misty-aarch64-apple-darwin"
    exe_intel="$2/Misty-x86_64-apple-darwin"
    ;;
  *)
    echo "Argument inconnu : $1" >&2
    exit 1
    ;;
esac

publish="$racine/publish"
nom="Misty-$version-macos-universal"
# un dossier de travail neuf à chaque fois : rien à effacer dans publish/
travail="$(mktemp -d)"
trap 'rm -rf "${travail:?}"' EXIT
dossier="$travail/archive/Misty-$version"
app="$dossier/Mistly Launcher.app"
mkdir -p "$publish" "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/Misty" \
  "$exe_arm" "$exe_intel"
# un exe qui manquerait d'une des deux puces ne démarrerait pas sur la moitié des Mac
lipo "$app/Contents/MacOS/Misty" -verify_arch arm64 x86_64
chmod 755 "$app/Contents/MacOS/Misty"
install -m 644 LICENSE.txt "$app/Contents/Resources/LICENSE.txt"

# icône : les tailles attendues par macOS, tirées de icone.png (256 px)
icones="$travail/icone.iconset"
mkdir -p "$icones"
for t in 16 32 128 256; do
  sips -z "$t" "$t" crates/misty-app/assets/icone.png --out "$icones/icon_${t}x${t}.png" >/dev/null
done
for t in 16 32 128; do
  sips -z "$((t * 2))" "$((t * 2))" crates/misty-app/assets/icone.png --out "$icones/icon_${t}x${t}@2x.png" >/dev/null
done
iconutil -c icns "$icones" -o "$app/Contents/Resources/Mistly.icns"

# numéros seuls : macOS refuse « 0.5.4-beta.1 » dans CFBundleVersion ; la version entière est dans
# MistlyVersion, que lit l'installateur (Mistly-Installer, src/application.rs)
numeros="${version%%-*}"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Mistly Launcher</string>
  <key>CFBundleDisplayName</key><string>Mistly Launcher</string>
  <key>CFBundleIdentifier</key><string>cc.mistly.launcher</string>
  <key>CFBundleExecutable</key><string>Misty</string>
  <key>CFBundleIconFile</key><string>Mistly</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$numeros</string>
  <key>CFBundleVersion</key><string>$numeros</string>
  <key>MistlyVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.games</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSSupportsAutomaticGraphicsSwitching</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Voice chat mods use the microphone in game.</string>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Mistly Launcher</string>
      <key>CFBundleURLSchemes</key><array><string>mistly</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

codesign --force --sign "${CODESIGN_IDENTITY:--}" "$app"
codesign --verify --strict "$app"

# sans les fichiers « ._… » que tar ajoute sur un Mac
COPYFILE_DISABLE=1 tar -C "$travail/archive" -czf "$publish/$nom.tar.gz" "Misty-$version"

# image disque : l'application et un lien vers le dossier Applications
image="$travail/dmg"
mkdir -p "$image"
cp -R "$app" "$image/"
ln -s /Applications "$image/Applications"
# Taille donnée, avec de la marge : hdiutil estime parfois trop juste et manque de place (l'image est
# compressée, la marge ne pèse rien). Sans -quiet, qui cacherait aussi la raison d'un échec. macOS
# tient parfois encore le volume provisoire (« Resource busy ») : on réessaie.
taille="$(($(du -sm "$image" | cut -f1) + 100))"
essai=1
until hdiutil create -volname "Mistly Launcher" -srcfolder "$image" -size "${taille}m" -fs HFS+ -ov \
  -format UDZO "$publish/$nom.dmg"; do
  [ "$essai" -lt 4 ] || { echo "Image disque impossible après $essai essais" >&2; exit 1; }
  echo "Image disque : essai $essai raté, on recommence dans $((essai * 5)) s" >&2
  sleep "$((essai * 5))"
  essai=$((essai + 1))
done
echo "Archives : $publish/$nom.tar.gz et $publish/$nom.dmg"
