#!/bin/sh
# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only
#
# Installs the app on the phone or emulator that adb knows, starts it, opens a shared link, and looks
# whether it is still alive. Then the same with the app for Google Play. Leaves pictures in android/out.
#
set -eu
cd "$(dirname "$0")/.."

PACKAGE=io.github.pacifaist.tailzap
LINK="https://tailzap.example.com/#AfRVV3lxRVV3lxRVV3lxRVV3lxRVV3lxRVV3lxRVV3lxAA"

alive() {
    adb logcat -c
    adb shell am start -W -n $PACKAGE/.MainActivity
    sleep 12
    adb exec-out screencap -p > out/$1-start.png
    adb shell am start -W -n $PACKAGE/.MainActivity -a android.intent.action.SEND -t text/plain --es android.intent.extra.TEXT "'$LINK'"
    sleep 8
    adb exec-out screencap -p > out/$1-link.png

    adb shell pidof $PACKAGE || { echo "The app is gone." >&2; adb logcat -d -b crash >&2; exit 1; }
    if adb logcat -d | grep -E "FATAL EXCEPTION|has died" | grep -q "$PACKAGE\|AndroidRuntime"; then
        adb logcat -d -b crash >&2
        exit 1
    fi
}

adb install -r out/tailzap-*.apk
alive apk
test/play.sh
alive play
