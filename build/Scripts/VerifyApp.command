#!/bin/zsh
set -euo pipefail
app="${1:?Pass the app bundle}"
name="essay recording"
identifier="com.zhangchengze.essayrecording"
plist="$app/Contents/Info.plist"
fail() { echo "Cannot package $name: $1" >&2; exit 1; }
[[ "${app:t}" == "$name.app" && -x "$app/Contents/MacOS/$name" ]] || fail "the application name or executable changed"
for key in CFBundleName CFBundleDisplayName CFBundleExecutable; do
    [[ "$(plutil -extract "$key" raw "$plist")" == "$name" ]] || fail "$key changed"
done
[[ "$(plutil -extract CFBundleIdentifier raw "$plist")" == "$identifier" ]] || fail "the bundle identifier changed"
framework="$app/Contents/Frameworks/Sparkle.framework"
[[ -x "$framework/Sparkle" && -x "$framework/Versions/Current/Autoupdate" ]] || fail "missing Sparkle updater"
[[ "$(plutil -extract CFBundleShortVersionString raw "$framework/Resources/Info.plist")" == "2.11.0" ]] || fail "unexpected Sparkle version"
for key in SURequireSignedFeed SURequireFeedBundleIdentifier SUVerifyUpdateBeforeExtraction; do
    [[ "$(plutil -extract "$key" raw "$plist")" == true ]] || fail "missing update signature requirement"
done
codesign --verify --deep --strict "$app"
if [[ "${ESSAY_SIGN_IDENTITY:-}" == "-" ]]; then
    codesign -dv "$app" 2>&1 | grep -q '^Signature=adhoc' || fail "expected an explicit ad hoc build"
else
    team="${DEVELOPMENT_TEAM:-T75ZC285FP}"
    [[ "$team" =~ '^[A-Z0-9]{10}$' ]] || fail "invalid signing team"
    codesign --verify -R="identifier \"$identifier\" and anchor apple generic and certificate leaf[subject.OU] = \"$team\"" "$app"
    requirement=$(codesign -d -r- "$app" 2>&1 | sed -n 's/^designated => //p')
    [[ -n "$requirement" && "$requirement" != *cdhash* ]] || fail "the signing identity is tied to this build"
fi
