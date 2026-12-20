#!/bin/sh
set -eu
cd "$(dirname "$0")"
support="$HOME/Library/Application Support/KKS Dictate"
dest="$HOME/Applications/KKS Dictate.app"
speech="$support/Speech"
# This public fingerprint stays outside the checkout and survives cargo clean.
# Never replace a permission-bearing app with an anonymous build.
pin="$support/signing.sha1"
identity=$(cat "$pin" 2>/dev/null || :)
case "$identity" in
    *[!0-9A-Fa-f]*|'') identity='' ;;
esac
if [ "${#identity}" -ne 40 ]; then
    echo "KKS needs a pinned code-signing certificate in $pin. See kks-reader/desktop/README.md." >&2
    exit 1
fi
if ! /usr/bin/security find-identity -p codesigning | grep -iqF " $identity "; then
    echo "KKS signing identity $identity unavailable. Check the login keychain. App unchanged." >&2
    exit 1
fi
sign() {
    /usr/bin/codesign --force --timestamp=none --sign "$identity" "$1"
    /usr/bin/codesign --verify --strict -R="certificate leaf = H\"$identity\"" "$1"
}
# Check the offline inputs before building. Check again on the copied files
# before signing, so a concurrent replacement cannot change what we sign.
verify_speech() {
    (cd "$1" && /usr/bin/shasum -a 256 -c <<'HASHES'
2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f  silero_vad.onnx
fa585fabbea65b823b9a8f7e27d46aee3989d1be7e36b528203d3a1fd613aae7  libonnxruntime.1.32.0.dylib
HASHES
    )
}
if ! verify_speech "$speech"; then
    echo "Restore the pinned speech files in $speech. See desktop/README.md. App unchanged." >&2
    exit 1
fi

# Only build-time inputs depend on Cargo. Respect each workspace's config.
target_dir() {
    (cd "$1" && cargo metadata --locked --offline --no-deps --format-version 1 |
        /usr/bin/plutil -extract target_directory raw -o - -)
}
reader=$(target_dir ..)
recent=$(target_dir ../recent)
(cd ../recent && cargo build --locked --offline --release -j1 --features mouth-client --bin kks-recent --bin kks-voice-reader)
(cd .. && cargo build --locked --offline --release -j1 --bin kks-reader)

# Stage on the destination volume. Only this invocation owns the stage.
mkdir -p "$HOME/Applications"
stage=$(mktemp -d "$HOME/Applications/.kks-install.XXXXXXXX")
app="$stage/KKS Dictate.app"
trap 'rm -rf "$stage"' EXIT
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Helpers" "$contents/Frameworks" "$contents/Resources/Transformations"
(cd liminal && GOPROXY=off go build -mod=readonly -o "$contents/Helpers/kks-widget" .)
cp Transformations/*.md "$contents/Resources/Transformations/"
cp Info.plist "$contents/"
cp "$recent/release/kks-recent" "$recent/release/kks-voice-reader" "$reader/release/kks-reader" "$contents/Helpers/"
cp "$speech/silero_vad.onnx" "$speech/libonnxruntime.1.32.0.dylib" "$stage/"
verify_speech "$stage"
mv "$stage/silero_vad.onnx" "$contents/Resources/"
mv "$stage/libonnxruntime.1.32.0.dylib" "$contents/Frameworks/libonnxruntime.dylib"
cp "$speech/Silero-LICENSE.txt" "$speech/ONNX-LICENSE.txt" "$speech/ThirdPartyNotices.txt" "$contents/Resources/"
MACOSX_DEPLOYMENT_TARGET=14.0 swiftc -swift-version 6 -parse-as-library -warnings-as-errors -O \
  -module-cache-path "$reader/desktop-swift-modules" ./*.swift -o "$contents/MacOS/Dictate"
sign "$contents/Frameworks/libonnxruntime.dylib"
for helper in kks-recent kks-voice-reader kks-reader kks-widget; do
    sign "$contents/Helpers/$helper"
done
sign "$app"
/usr/bin/codesign --verify --deep --strict -R='identifier "au.ablative.kks.dictate"' "$app"
# Publish in one filesystem operation. If an upgrade is interrupted, the
# complete old or new application remains at its normal location.
if [ -e "$dest" ]; then
    /usr/bin/codesign --verify --strict -R="identifier \"au.ablative.kks.dictate\" and certificate leaf = H\"$identity\"" "$dest"
    swift -module-cache-path "$reader/desktop-swift-modules" -e '
        import Darwin
        if renamex_np(CommandLine.arguments[1], CommandLine.arguments[2], UInt32(RENAME_SWAP)) != 0 {
            perror("KKS installation failed")
            exit(1)
        }
    ' "$app" "$dest"
else
    mv "$app" "$dest"
fi
echo "Installed $dest"
