#!/bin/sh
# Copyright (C) 2026 Manuel Herrador Muñoz
# SPDX-License-Identifier: AGPL-3.0-only
#
# Builds the Android app with the tools of the Android SDK and nothing else: no Gradle, no libraries,
# nothing to download. First build the page, then this:
#
#   cargo xtask web
#   android/build.sh
#       android/out/tailzap-0.3.3.apk
#
# Needs ANDROID_HOME (with a build-tools and platforms;android-36) and a JDK, 17 or newer.
#
# If the app should know your server from the start, and open its links by itself:
#
#   SERVER=tailzap.example.com android/build.sh
#
# That also writes out/assetlinks.json. Put it into web/.well-known/ before you deploy the page. Android
# asks your server for it, and then trusts the app with its links.
#
# Without a key, this signs with a throwaway one, which is fine for trying things out. Phones only accept
# an update that has the same key as the app before. So for everybody else, use your own and keep it safe:
#
#   KEYSTORE=tailzap.jks KEY_ALIAS=tailzap STORE_PASS=... android/build.sh
#
# For Google Play: BUNDLETOOL=/path/to/bundletool-all.jar also makes out/tailzap-0.3.3.aab. Play takes down apps
# that link to a page for donations, so both files come without that button then. This needs aapt2 as well.
#
# Only for our own tests: LAB=/path/to/certificate.pem makes an app that trusts the server with that
# certificate, and that lets a computer look inside. Never give such an app to anybody.
#
set -eu
cd "$(dirname "$0")"

MIN=29
TARGET=36
PACKAGE=io.github.pacifaist.tailzap
NAME=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
# 1.2.3 becomes 10203, so that every version has a higher number than the one before.
CODE=$(echo "$NAME" | awk -F. '{ print $1 * 10000 + $2 * 100 + $3 }')
SERVER=${SERVER:-}

SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-/usr/lib/android-sdk}}
TOOLS=$(ls -d "$SDK"/build-tools/* 2>/dev/null | sort -V | tail -1)
# Every tool can also come from somewhere else. Debian and Ubuntu have packages for all of them, with the
# older dalvik-exchange in place of d8: AAPT=aapt ZIPALIGN=zipalign APKSIGNER=apksigner DX=dalvik-exchange
AAPT=${AAPT:-$TOOLS/aapt}
D8=${D8:-$TOOLS/d8}
ZIPALIGN=${ZIPALIGN:-$TOOLS/zipalign}
APKSIGNER=${APKSIGNER:-$TOOLS/apksigner}
ANDROID_JAR=${ANDROID_JAR:-$SDK/platforms/android-$TARGET/android.jar}
# Old tools can't read the newest Android. For them, an older one that has everything we need will do.
TOOL_JAR=${TOOL_JAR:-$ANDROID_JAR}
JDK=${JAVA_HOME:+$JAVA_HOME/bin/}

[ -f "$ANDROID_JAR" ] || { echo "Set ANDROID_HOME to your Android SDK, and get 'platforms;android-$TARGET' and a build-tools with sdkmanager." >&2; exit 1; }
[ -f ../dist/tz_web_bg.wasm ] || { echo "Build the page first: cargo xtask web" >&2; exit 1; }

W=out/work
rm -rf $W
mkdir -p $W/gen $W/res $W/assets

if [ -z "${KEYSTORE:-}" ]; then
    KEYSTORE=out/throwaway.jks KEY_ALIAS=throwaway STORE_PASS=throwaway
    [ -f $KEYSTORE ] || "${JDK}keytool" -genkeypair -keystore $KEYSTORE -alias $KEY_ALIAS -storepass $STORE_PASS \
        -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=Throwaway" 2>/dev/null
fi
export STORE_PASS

# The parts that know nothing about Android are tested first, on this computer.
"${JDK}javac" -encoding UTF-8 -d $W/test java/io/github/pacifaist/tailzap/Link.java \
    java/io/github/pacifaist/tailzap/Site.java test/*.java
"${JDK}java" -cp $W/test io.github.pacifaist.tailzap.Checks ../dist

# The page goes into the app as it is.
cp -R ../dist $W/assets/web
rm -rf $W/assets/web/.well-known $W/assets/web/play
if [ -n "${BUNDLETOOL:-}" ]; then
    sed -i.old 's|<a class="donate"[^>]*>.*Donate</a>||' $W/assets/web/index.html && rm $W/assets/web/index.html.old
    if grep -qi 'whydonate' $W/assets/web/index.html; then echo "There is still a link for donations" >&2; exit 1; fi
fi
cp -R res/. $W/res
cp AndroidManifest.xml $W/AndroidManifest.xml
if [ -n "$SERVER" ]; then
    case $SERVER in *[!a-z0-9.:-]* | *.) echo "SERVER should look like tailzap.example.com" >&2; exit 1 ;; esac
    sed -i.old "s|\(<string name=\"server\"[^>]*>\)|\1$SERVER|" $W/res/values/strings.xml && rm $W/res/values/strings.xml.old
    LINKS='<intent-filter android:autoVerify="true">\
                <action android:name="android.intent.action.VIEW" />\
                <category android:name="android.intent.category.DEFAULT" />\
                <category android:name="android.intent.category.BROWSABLE" />\
                <data android:scheme="https" android:host="'"${SERVER%%:*}"'" android:path="/" />\
            </intent-filter>'
    sed -i.old "s|<!-- LINKS:.*-->|$LINKS|" $W/AndroidManifest.xml && rm $W/AndroidManifest.xml.old
fi

if [ -n "${LAB:-}" ]; then
    mkdir -p $W/res/raw $W/res/xml
    cp "$LAB" $W/res/raw/lab.pem
    echo '<network-security-config><debug-overrides><trust-anchors><certificates src="@raw/lab" /></trust-anchors></debug-overrides></network-security-config>' > $W/res/xml/lab.xml
    sed -i.old 's|<application|<application android:debuggable="true" android:networkSecurityConfig="@xml/lab"|' $W/AndroidManifest.xml && rm $W/AndroidManifest.xml.old
fi

# Resources.
"$AAPT" package -f -F $W/unaligned.apk -M $W/AndroidManifest.xml -S $W/res -A $W/assets -I "$TOOL_JAR" -J $W/gen \
    --version-code "$CODE" --version-name "$NAME" --min-sdk-version $MIN --target-sdk-version $TARGET

# Code. $1 has the numbers of the resources, and they end up inside the code. aapt and aapt2 count
# differently, so code that was made with the numbers of one crashes with the resources of the other.
code() {
    mkdir -p $2/classes $2/dex
    find java "$1" -name '*.java' | sort > $2/sources
    "${JDK}javac" -Xlint:all,-options,-classfile,-serial -encoding UTF-8 -source 8 -target 8 -bootclasspath "$ANDROID_JAR" -d $2/classes @$2/sources
    rm $2/classes/$(echo $PACKAGE | tr . /)/R*.class
    if [ -n "${DX:-}" ]; then
        "$DX" --dex --min-sdk-version=$MIN --output=$2/dex/classes.dex $2/classes
    else
        find $2/classes -name '*.class' | sort > $2/compiled
        "$D8" --release --min-api $MIN --lib "$TOOL_JAR" --output $2/dex @$2/compiled
    fi
    touch -t 198001010000 $2/dex/classes.dex
}
code $W/gen $W

# Package, align, sign.
(cd $W/dex && zip -q -X -9 ../unaligned.apk classes.dex)
"$ZIPALIGN" -f 4 $W/unaligned.apk $W/aligned.apk
"$APKSIGNER" sign --ks "$KEYSTORE" --ks-key-alias "$KEY_ALIAS" --ks-pass env:STORE_PASS --min-sdk-version $MIN \
    --v1-signing-enabled false --v2-signing-enabled true --v3-signing-enabled true --v4-signing-enabled false \
    --out out/tailzap-"$NAME".apk $W/aligned.apk
"$APKSIGNER" verify --min-sdk-version $MIN out/tailzap-"$NAME".apk

if [ -n "${BUNDLETOOL:-}" ]; then
    B=$W/bundle
    mkdir -p $B/base/dex $B/gen
    "${AAPT2:-$TOOLS/aapt2}" compile --dir $W/res -o $B/res.zip
    "${AAPT2:-$TOOLS/aapt2}" link --proto-format -o $B/linked.zip -I "$TOOL_JAR" --manifest $W/AndroidManifest.xml -A $W/assets --java $B/gen \
        --version-code "$CODE" --version-name "$NAME" --min-sdk-version $MIN --target-sdk-version $TARGET --auto-add-overlay $B/res.zip
    code $B/gen $B
    (cd $B/base && unzip -q ../linked.zip && mkdir manifest && mv AndroidManifest.xml manifest/ && cp ../dex/classes.dex dex/ && zip -q -r -X ../base.zip .)
    rm -f out/tailzap-"$NAME".aab
    # Play would only bring the words in the language of the phone. But people can choose another one in the app.
    echo '{ "optimizations": { "splitsConfig": { "splitDimension": [{ "value": "LANGUAGE", "negate": true }] } } }' > $B/config.json
    "${JDK}java" -jar "$BUNDLETOOL" build-bundle --modules=$B/base.zip --config=$B/config.json --output=out/tailzap-"$NAME".aab
    "${JDK}jarsigner" -keystore "$KEYSTORE" -storepass:env STORE_PASS -sigalg SHA256withRSA -digestalg SHA-256 out/tailzap-"$NAME".aab "$KEY_ALIAS" > /dev/null
    ls -l out/tailzap-"$NAME".aab
fi

if [ -n "$SERVER" ]; then
    PRINT=$("${JDK}keytool" -list -v -keystore "$KEYSTORE" -alias "$KEY_ALIAS" -storepass:env STORE_PASS 2>/dev/null | sed -n 's/.*SHA256: //p' | head -1)
    cat > out/assetlinks.json <<JSON
[{
  "relation": ["delegate_permission/common.handle_all_urls"],
  "target": { "namespace": "android_app", "package_name": "$PACKAGE", "sha256_cert_fingerprints": ["$PRINT"] }
}]
JSON
fi

ls -l out/tailzap-"$NAME".apk
