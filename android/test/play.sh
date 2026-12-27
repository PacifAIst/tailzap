#!/bin/sh
# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only
#
# Installs the app on the phone or emulator that adb knows, in the way Google Play does: made from the
# bundle, for this very phone. Needs BUNDLETOOL.
#
set -eu
cd "$(dirname "$0")/.."

rm -f out/play.apks
java -jar "$BUNDLETOOL" build-apks --bundle="$(ls out/tailzap-*.aab)" --output=out/play.apks --connected-device --adb="$(command -v adb)" \
    --ks=out/throwaway.jks --ks-key-alias=throwaway --ks-pass=pass:throwaway
adb uninstall io.github.pacifaist.tailzap > /dev/null 2>&1 || true
java -jar "$BUNDLETOOL" install-apks --apks=out/play.apks --adb="$(command -v adb)"
