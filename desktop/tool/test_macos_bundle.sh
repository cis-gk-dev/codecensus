#!/bin/bash
# Tests the packaged macOS desktop app the way a clean Mac would meet it, as far
# as one CI runner can (docs/desktop-macos-bundle.md says what it cannot).
#
#   test_macos_bundle.sh <dmg> <fixture dir> <expected version> <arch>=<release scanner> ...
#
# <arch>=<release scanner> names, for each architecture the CLI release was built
# for (arm64, x86_64), the codecensus binary taken from that release archive.
# The bundled scanner must hold exactly those architectures.
#
# Set SKIP_OFFLINE=1 to skip the part that needs sudo (the pf outbound block).
# Set EXPECTED_SIGNATURE=developer-id once release.yml signs the app (#28).
set -euo pipefail

dmg=${1:?dmg}
fixture=${2:?fixture}
version=${3:?version}
shift 3
# macOS ships bash 3.2, which has no associative arrays.
pairs=("$@")
[ ${#pairs[@]} -gt 0 ] || { echo "no <arch>=<scanner> given" >&2; exit 2; }
arches=()
for pair in "${pairs[@]}"; do arches+=("${pair%%=*}"); done
release_scanner() {
  for pair in "${pairs[@]}"; do
    [ "${pair%%=*}" = "$1" ] && { echo "${pair#*=}"; return; }
  done
  echo "no release scanner given for $1" >&2
  return 1
}
expected_signature=${EXPECTED_SIGNATURE:-adhoc}
host=$(uname -m)
group=codecensus_offline
work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/codecensus-bundle-test.XXXXXX")
mnt="$work/mnt"
pf_token=
app_pid=
pf_loaded=0
group_created=0

step() { printf '\n== %s\n' "$*"; }
fail() { echo "FAIL: $*" >&2; exit 1; }

cleanup() {
  set +e
  [ -n "$app_pid" ] && kill "$app_pid" 2>/dev/null
  if [ "$pf_loaded" = 1 ]; then
    sudo -n pfctl -f /etc/pf.conf 2>/dev/null
    [ -n "$pf_token" ] && sudo -n pfctl -X "$pf_token" 2>/dev/null
  fi
  [ "$group_created" = 1 ] && sudo -n dseditgroup -o delete "$group" 2>/dev/null
  mount | grep -q " on $mnt " && hdiutil detach -quiet -force "$mnt"
}
trap cleanup EXIT

sorted() { tr ' ' '\n' | grep . | sort | tr '\n' ' '; }
# Hash of the machine code and data of one architecture. Re-signing changes a
# few header bytes of a Mach-O file, so the whole file cannot be compared.
code_digest() { { otool -arch "$1" -tX "$2"; otool -arch "$1" -dX "$2"; } | shasum -a 256 | cut -d' ' -f1; }
entitlements() { codesign -d --entitlements :- "$1" 2>/dev/null | plutil -convert json -o - -; }
packets_blocked() {
  sudo -n pfctl -vvsr 2>/dev/null | awk '
    /^[@0-9 ]*block return out/ { want = 1; next }
    want && /Packets:/ { for (i = 1; i <= NF; i++) if ($i == "Packets:") sum += $(i + 1); want = 0 }
    END { print sum + 0 }'
}
# The runner's sudoers allows `sudo -u` but not `sudo -g`, so root drops to the
# runner's user and the blocked group itself, then runs the command.
run_in_offline_group() {
  sudo -n /usr/bin/python3 -c 'import os, sys
uid, gid, home = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
os.setgroups([gid]); os.setgid(gid); os.setuid(uid)
os.environ["HOME"] = home
os.execvp(sys.argv[4], sys.argv[4:])' "$(id -u)" "$group_id" "$HOME" "$@"
}

step "Open the disk image and copy the app to a fresh folder"
mkdir -p "$mnt" "$work/fresh/Applications"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$mnt" "$dmg"
[ "$(readlink "$mnt/Applications")" = /Applications ] || fail "the dmg has no Applications shortcut"
ditto "$mnt/codecensus_desktop.app" "$work/fresh/Applications/codecensus_desktop.app"
hdiutil detach -quiet "$mnt"
app="$work/fresh/Applications/codecensus_desktop.app"
scanner="$app/Contents/Helpers/codecensus"
[ -x "$app/Contents/MacOS/codecensus_desktop" ] || fail "app executable missing"
[ -x "$scanner" ] || fail "bundled scanner missing at Contents/Helpers/codecensus"

step "Architectures: the scanner holds exactly ${arches[*]}, the app at least those"
want=$(echo "${arches[*]}" | sorted)
[ "$(lipo -archs "$scanner" | sorted)" = "$want" ] || fail "scanner has '$(lipo -archs "$scanner")', expected '${arches[*]}'"
for arch in "${arches[@]}"; do
  lipo "$app/Contents/MacOS/codecensus_desktop" -verify_arch "$arch" || fail "app executable has no $arch slice"
done

step "Signature status is $expected_signature"
codesign --verify --deep --strict "$app"
for target in "$app" "$scanner"; do
  details=$(codesign -dv "$target" 2>&1)
  if [ "$expected_signature" = adhoc ]; then
    grep -q 'Signature=adhoc' <<<"$details" || fail "$target is not ad-hoc signed: $details"
  else
    grep -q 'Authority=Developer ID Application' <<<"$details" || fail "$target is not Developer ID signed: $details"
  fi
done

step "Entitlements: sandboxed, files only in Downloads and in folders the user picks, no network, scanner inherits"
app_ent=$(entitlements "$app")
# The default output folder is ~/Downloads/codecensus (downloads.read-write); the
# folder to scan and any other output folder come from the system panel or a
# drop (user-selected.read-write). Nothing else, so the list is compared whole.
# get-task-allow is added by Xcode's ad-hoc "sign to run locally" and is not a grant.
jq -e '.["com.apple.security.app-sandbox"] == true
  and ([keys[] | select(. != "com.apple.security.get-task-allow")] | sort)
      == ["com.apple.security.app-sandbox",
          "com.apple.security.files.downloads.read-write",
          "com.apple.security.files.user-selected.read-write"]
  and .["com.apple.security.files.downloads.read-write"] == true
  and .["com.apple.security.files.user-selected.read-write"] == true' <<<"$app_ent" >/dev/null \
  || fail "unexpected app entitlements: $app_ent"
scanner_ent=$(entitlements "$scanner")
jq -e '.["com.apple.security.app-sandbox"] == true and .["com.apple.security.inherit"] == true' <<<"$scanner_ent" >/dev/null \
  || fail "unexpected scanner entitlements: $scanner_ent"

step "Bundled scanner holds the release code for each architecture"
for arch in "${arches[@]}"; do
  bundled=$(code_digest "$arch" "$scanner")
  released=$(code_digest "$arch" "$(release_scanner "$arch")")
  [ "$bundled" = "$released" ] || fail "$arch code in the app ($bundled) differs from the release's ($released)"
  echo "$arch: $bundled"
done

step "Unsigned-download behavior (information only)"
cp -R "$app" "$work/quarantined.app"
xattr -w com.apple.quarantine "0081;00000000;Safari;" "$work/quarantined.app"
spctl --assess --type execute --verbose=4 "$work/quarantined.app" 2>&1 || echo "spctl exit $? (expected for an unsigned download)"

step "Scan the fixture with the bundled scanner's code and compare with the release scanner"
# The bundled scanner carries sandbox-inherit entitlements and only starts as a
# child of the sandboxed app, so scan with a copy of its slice signed without them.
mkdir "$work/plain"
lipo "$scanner" -thin "$host" -output "$work/plain/codecensus"
codesign --force --sign - "$work/plain/codecensus"
[ "$("$work/plain/codecensus" version | head -n 1)" = "codecensus $version" ] || fail "version line is not 'codecensus $version'"
"$(release_scanner "$host")" scan "$fixture" --privacy hashed --out "$work/reference"
"$work/plain/codecensus" scan "$fixture" --privacy hashed --out "$work/unblocked"
summary() { jq -c '{files: .coverage.files_total, totals: .inventory.totals, version: .meta.collector_version}' "$1/codecensus-report.json"; }
[ "$(summary "$work/unblocked")" = "$(summary "$work/reference")" ] || fail "report differs from the release scanner's"
jq -e '.files > 0 and .version == "'"$version"'"' <<<"$(summary "$work/unblocked")" >/dev/null || fail "report is empty or has the wrong version"
test -s "$work/unblocked/codecensus-report.html" || fail "HTML report missing"
echo "scan: $(summary "$work/unblocked")"

if [ "${SKIP_OFFLINE:-}" = 1 ]; then
  echo "SKIP_OFFLINE=1: the outbound-block test was not run"
  echo "Bundle test passed (without the offline part)."
  exit 0
fi

step "Block outbound traffic for one group with pf"
sudo -n dseditgroup -o create -i 1099 "$group"
group_created=1
group_id=$(dscl . -read "/Groups/$group" PrimaryGroupID | awk '{print $2}')
cat >"$work/pf.rules" <<EOF
pass out quick on lo0 all
block return out quick proto { tcp, udp } all group $group
EOF
pf_loaded=1
pf_token=$(sudo -n pfctl -E 2>&1 | awk '/Token/ {print $3}')
sudo -n pfctl -f "$work/pf.rules"
sudo -n pfctl -sr

step "Positive control: the same request works outside the group and fails inside it"
curl --silent --show-error --fail --max-time 20 --output /dev/null https://github.com/ \
  || fail "the network is not reachable outside the group, so the control proves nothing"
if run_in_offline_group /usr/bin/curl --silent --max-time 15 --output /dev/null https://github.com/; then
  fail "a request from the blocked group reached the network"
fi
control=$(packets_blocked)
[ "$control" -gt 0 ] || { sudo -n pfctl -vvsr; fail "the block rule counted no packets for the control"; }
echo "control: blocked, $control packets counted by the block rule"

step "Scan the fixture in the blocked group"
run_in_offline_group "$work/plain/codecensus" scan "$fixture" --privacy hashed --out "$work/blocked"
[ "$(summary "$work/blocked")" = "$(summary "$work/reference")" ] || fail "blocked scan differs from the reference"

step "Start the packaged app in the blocked group"
run_in_offline_group "$app/Contents/MacOS/codecensus_desktop" >"$work/app.log" 2>&1 &
sleep 10
# sudo runs the app in a child process; pick the app by its path in the copy this script made.
app_pid=$(ps -axo pid=,comm= | awk -v exe="$app/Contents/MacOS/codecensus_desktop" '$2 == exe {print $1; exit}')
[ -n "$app_pid" ] || { cat "$work/app.log"; fail "the app is not running after 10 s"; }
ps -axo pid,ppid,uid,gid,rgid,comm | grep -e PID -e codecensus || true
[ "$(ps -o rgid= -p "$app_pid" | tr -d ' ')" = "$group_id" ] || fail "the app (pid $app_pid) is not running in group $group"
connections=$(lsof -nP -a -p "$app_pid" -i 2>/dev/null | grep -v -e '127.0.0.1' -e '\[::1\]' -e COMMAND || true)
[ -z "$connections" ] || fail "the app holds network sockets: $connections"
kill "$app_pid"
sleep 2

step "No packet from the app or the scanner reached the block rule"
final=$(packets_blocked)
[ "$final" = "$control" ] || { sudo -n pfctl -vvsr; fail "blocked packets rose from $control (control only) to $final"; }
echo "pf: $final blocked packets in total, all from the control"
echo "Bundle test passed."
