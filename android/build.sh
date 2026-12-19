#!/usr/bin/env bash
# ovsb-L Studio APK build — manual (aapt2 + javac + d8 + apksigner), no Gradle.
# Credits: bugsappetit.
# Env overrides: ANDROID_SDK, JAVA_HOME, BT_VERSION, PLATFORM.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
REPO="$(cd "$HERE/.." && pwd)"
SDK="${ANDROID_SDK:-$HOME/dev/env/android-sdk}"
BT="$SDK/build-tools/${BT_VERSION:-36.0.0}"
ANDROID_JAR="$SDK/platforms/${PLATFORM:-android-36}/android.jar"
export JAVA_HOME="${JAVA_HOME:-$HOME/workspace/idroid-pf3/.tools/jdk-21}"
export PATH="$JAVA_HOME/bin:$PATH"
BUILD="$HERE/.build"
OUT="${1:-$HERE/ovsb-l-studio.apk}"
MIN_SDK=26; TARGET_SDK=34; VERSION_CODE=2; VERSION_NAME="0.1.1"

rm -rf "$BUILD"; mkdir -p "$BUILD/classes" "$BUILD/dex" "$BUILD/assets/examples" "$BUILD/assets/docs"
# Bundle examples + docs from the repo so the app always ships current ones.
cp "$REPO"/examples/*.ovsb "$BUILD/assets/examples/"
cp "$HERE"/examples-extra/*.ovsb "$BUILD/assets/examples/"
cp "$REPO"/docs/*.md "$BUILD/assets/docs/"
cp "$REPO/README.md" "$BUILD/assets/docs/00-README.md"

echo "[build] aapt2 compile+link"
"$BT/aapt2" compile --dir "$HERE/res" -o "$BUILD/res.zip"
"$BT/aapt2" link --manifest "$HERE/AndroidManifest.xml" -I "$ANDROID_JAR" \
    --min-sdk-version "$MIN_SDK" --target-sdk-version "$TARGET_SDK" \
    --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" \
    -A "$BUILD/assets" -o "$BUILD/base.apk" "$BUILD/res.zip"

echo "[build] javac"
javac -source 17 -target 17 -cp "$ANDROID_JAR" -d "$BUILD/classes" \
    "$HERE"/src/dev/bugsappetit/ovsbl/*.java

echo "[build] d8"
(cd "$BUILD/classes" && jar --create --file "$BUILD/classes.jar" .)
"$BT/d8" --release --min-api "$MIN_SDK" --lib "$ANDROID_JAR" \
    --output "$BUILD/dex" "$BUILD/classes.jar"

echo "[build] package"
mkdir -p "$BUILD/apk" && cd "$BUILD/apk" && unzip -q -o "$BUILD/base.apk"
cp "$BUILD/dex/classes.dex" .
# resources.arsc must be STORED (Android 11+ refuses compressed).
zip -q -0 -X "$BUILD/unsigned.apk" resources.arsc
zip -q -r -X "$BUILD/unsigned.apk" . -x resources.arsc
"$BT/zipalign" -f 4 "$BUILD/unsigned.apk" "$BUILD/aligned.apk"

KS="$HERE/.tools/debug.keystore"
mkdir -p "$HERE/.tools"
if [ ! -f "$KS" ]; then
    keytool -genkeypair -keystore "$KS" -storepass android -keypass android \
        -alias ovsbl -keyalg RSA -keysize 2048 -validity 10000 \
        -dname "CN=ovsb-L Studio, O=bugsappetit" >/dev/null 2>&1
fi
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android --key-pass pass:android \
    --min-sdk-version 1 --v1-signing-enabled true \
    --v2-signing-enabled true --v3-signing-enabled true \
    --out "$OUT" "$BUILD/aligned.apk"
"$BT/apksigner" verify --verbose --min-sdk-version 1 "$OUT" | head -5
"$BT/aapt2" dump badging "$OUT" | head -4
ls -l "$OUT"
echo "[build] OK: $OUT"
