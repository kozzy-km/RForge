#!/usr/bin/env bash
# Compile the Reforge Android Java sources into crates/rustudio-android/classes.dex.
#
# The checked-in classes.dex is a convenience for local `x build` runs; CI
# (.github/workflows/android-apk.yml) always recompiles it from these sources,
# so a released APK never depends on the checked-in binary. Run this after
# editing any file under crates/rustudio-android/java/ and before a local
# `x build`, so the DEX matches the manifest's package
# (com.rustudioreforge.androidapp).
#
# Requires: a JDK (javac) and the Android SDK build-tools (d8). Set
# ANDROID_HOME (or ANDROID_SDK_ROOT) to the SDK, or put d8 on PATH.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PKG_DIR="crates/rustudio-android/java/com/rustudioreforge/androidapp"
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"

if ! command -v javac >/dev/null 2>&1; then
  echo "error: javac not found. Install a JDK (17+) and put it on PATH." >&2
  exit 1
fi

# Locate android.jar and d8 from the SDK (newest installed build-tools).
if [ -n "$SDK" ]; then
  ANDROID_JAR="$(ls -1 "$SDK"/platforms/android-*/android.jar 2>/dev/null | sort -V | tail -1 || true)"
  D8="$(ls -1 "$SDK"/build-tools/*/d8 2>/dev/null | sort -V | tail -1 || true)"
else
  ANDROID_JAR=""
  D8="$(command -v d8 || true)"
fi
if [ -z "${ANDROID_JAR:-}" ] || [ ! -f "$ANDROID_JAR" ]; then
  echo "error: android.jar not found. Set ANDROID_HOME to an SDK with a platform installed." >&2
  exit 1
fi
if [ -z "${D8:-}" ]; then
  echo "error: d8 not found. Install Android build-tools and set ANDROID_HOME." >&2
  exit 1
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/classes" "$TMP/dex"

echo "javac -> $TMP/classes"
javac --release 11 -classpath "$ANDROID_JAR" -d "$TMP/classes" "$ROOT/$PKG_DIR"/*.java

echo "d8 -> classes.dex"
"$D8" --min-api 26 --lib "$ANDROID_JAR" --output "$TMP/dex" \
  "$TMP/classes/com/rustudioreforge/androidapp"/*.class

cp "$TMP/dex/classes.dex" "$ROOT/crates/rustudio-android/classes.dex"
echo "wrote crates/rustudio-android/classes.dex"
