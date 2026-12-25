#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
#
# Sets up an Aether box on Raspberry Pi OS Lite (64-bit), or updates one: run it again to update.
#
#   curl -fsSL https://raw.githubusercontent.com/KK4ODA/aether-hf/master/deploy/box/install.sh | sudo bash
#
# It downloads the newest Aether and RadioPost releases for 64-bit ARM, checks each file against
# its release's SHA256SUMS, and installs:
#   aetherd          the modem, its panel on 127.0.0.1:8515 (user aetherd)
#   radiopost panel  the RadioPost client's panel on 127.0.0.1:8620 (user radiopost)
#   aether-box       the only program listening on the network: port 80 leads to Aether's
#                    panel, 8080 to the RadioPost client's, both behind one passcode
# and a Wi-Fi network of the box's own, Aether-<callsign>, used when no known network is in range.
#
# Asked on the first run (from the terminal, or from these variables when there is none):
#   AETHER_BOX_CALLSIGN   names the box's Wi-Fi network
#   AETHER_BOX_PASSCODE   the passcode the phone signs in with (8 characters or more)
# Other variables: AETHER_BOX_NEW_PASSCODE=1 asks for a new passcode on a box already set up;
# AETHER_BOX_FROM=DIR installs from files already downloaded into DIR (the two archives and each
# release's SHA256SUMS, named aether-SHA256SUMS and radiopost-SHA256SUMS) instead of GitHub.
set -euo pipefail

say() { printf '%s\n' "$*"; }
fail() { printf 'aether-box install: %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || fail "run it as root (sudo bash)"
if [ "${AETHER_BOX_ANY_ARCH:-}" != 1 ]; then
  [ "$(uname -m)" = aarch64 ] || fail "this needs 64-bit Raspberry Pi OS (aarch64); this computer is $(uname -m). A Pi Zero 2 W, 3, 4 or 5 runs it; the first Pi Zero does not."
fi
command -v apt-get >/dev/null || fail "this needs Raspberry Pi OS or another Debian"

ask() {  # ask VAR "question" [secret]
  local var=$1 question=$2 secret=${3:-} value
  value=${!var:-}
  if [ -z "$value" ]; then
    [ -r /dev/tty ] || fail "$var is not set and there is no terminal to ask"
    if [ -n "$secret" ]; then
      read -r -s -p "$question " value </dev/tty; printf '\n' >/dev/tty
    else
      read -r -p "$question " value </dev/tty
    fi
  fi
  printf -v "$var" '%s' "$value"
}

STATE=/var/lib/aether-box
first_run=1
[ -f "$STATE/box.json" ] && first_run=0

if [ $first_run = 1 ] || [ "${AETHER_BOX_NEW_PASSCODE:-}" = 1 ]; then
  ask AETHER_BOX_PASSCODE "Passcode for the phone to sign in with (8 characters or more):" secret
  [ ${#AETHER_BOX_PASSCODE} -ge 8 ] || fail "the passcode needs 8 characters or more"
fi
if [ $first_run = 1 ]; then
  ask AETHER_BOX_CALLSIGN "Your callsign (names the box's Wi-Fi network):"
  AETHER_BOX_CALLSIGN=$(printf '%s' "$AETHER_BOX_CALLSIGN" | tr '[:lower:]' '[:upper:]' | tr -cd 'A-Z0-9/-')
  [ -n "$AETHER_BOX_CALLSIGN" ] || fail "a callsign is needed"
fi

say "Installing what the box needs from the system..."
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq curl python3 unzip libasound2 avahi-daemon network-manager >/dev/null

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# the newest release whose tag is v<version>, pre-releases included (Aether's are betas), and the
# URL of its asset matching a pattern
newest() {  # newest REPO REGEX -> "url sums_url"
  curl -fsSL "https://api.github.com/repos/$1/releases?per_page=30" | python3 -c '
import json, re, sys
pattern = re.compile(sys.argv[1])
for r in json.load(sys.stdin):
    if r.get("draft") or not re.fullmatch(r"v\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?", r["tag_name"]):
        continue
    assets = {a["name"]: a["browser_download_url"] for a in r["assets"]}
    hit = [u for n, u in assets.items() if pattern.fullmatch(n)]
    if hit and "SHA256SUMS" in assets:
        print(hit[0], assets["SHA256SUMS"])
        break
' "$2"
}

fetch() {  # fetch REPO REGEX LOCAL_NAME SUMS_NAME
  if [ -n "${AETHER_BOX_FROM:-}" ]; then
    local file
    file=$(find "$AETHER_BOX_FROM" -maxdepth 1 -regextype posix-extended -regex ".*/$2" | head -n1)
    [ -n "$file" ] || fail "no file matching $2 in $AETHER_BOX_FROM"
    cp "$file" "$work/$(basename "$file")"
    cp "$AETHER_BOX_FROM/$4" "$work/$4"
    printf '%s\n' "$(basename "$file")" >"$work/$3.name"
    return
  fi
  local urls url sums
  urls=$(newest "$1" "$2") || true
  [ -n "$urls" ] || fail "no release of $1 has a file matching $2"
  url=${urls% *}; sums=${urls#* }
  say "  $url"
  curl -fsSL -o "$work/$(basename "$url")" "$url"
  curl -fsSL -o "$work/$4" "$sums"
  printf '%s\n' "$(basename "$url")" >"$work/$3.name"
}

check() {  # check NAME SUMS
  local name sum
  name=$(cat "$work/$1.name")
  sum=$(awk -v n="$name" '$2 == n || $2 == "*" n { print $1 }' "$work/$2")
  [ -n "$sum" ] || fail "$name is not in its release's SHA256SUMS"
  [ "$(sha256sum "$work/$name" | cut -d' ' -f1)" = "$sum" ] || fail "$name does not match its SHA256SUMS: not installed"
  say "  $name: checksum matches"
}

say "Downloading Aether and RadioPost..."
fetch KK4ODA/aether-hf 'aetherd-[^/]*-aarch64-unknown-linux-gnu\.tar\.gz' aether aether-SHA256SUMS
fetch KK4ODA/RadioPost 'radiopost-tools-linux-arm64\.zip' radiopost radiopost-SHA256SUMS
check aether aether-SHA256SUMS
check radiopost radiopost-SHA256SUMS

tar -xzf "$work/$(cat "$work/aether.name")" -C "$work"
unzip -q "$work/$(cat "$work/radiopost.name")" -d "$work"
adir=$(find "$work" -maxdepth 1 -type d -name 'aetherd-*' | head -n1)
rdir=$(find "$work" -maxdepth 1 -type d -name 'radiopost-tools-*' | head -n1)
[ -x "$adir/aetherd" ] && [ -x "$adir/aether-box" ] || fail "the Aether archive has no aetherd and aether-box"
[ -x "$rdir/radiopost" ] || fail "the RadioPost archive has no radiopost"

say "Installing..."
id aetherd >/dev/null 2>&1 || useradd --system --home /var/lib/aetherd --create-home --groups audio,dialout,plugdev aetherd
id radiopost >/dev/null 2>&1 || useradd --system --home /var/lib/radiopost --create-home radiopost
id aether-box >/dev/null 2>&1 || useradd --system --home "$STATE" --create-home aether-box

# stopped first so the new files are what starts; aetherd releases the radio as it stops
systemctl stop aether-box radiopost-panel aetherd 2>/dev/null || true

install -m 0755 "$adir/aetherd" "$adir/aether-box" /usr/local/bin/
install -m 0755 "$rdir/radiopost" /usr/local/bin/
rm -rf /usr/local/share/aetherd/ui
install -d /usr/local/share/aetherd
cp -r "$adir/ui" /usr/local/share/aetherd/ui

install -d -o aetherd -g aetherd /etc/aetherd
if [ ! -f /etc/aetherd/station.toml ]; then
  /usr/local/bin/aetherd --example-config >/etc/aetherd/station.toml
  chown aetherd:aetherd /etc/aetherd/station.toml
  chmod 0640 /etc/aetherd/station.toml
fi

install -m 0644 "$adir/aetherd.service" /etc/systemd/system/aetherd.service
install -d /etc/systemd/system/aetherd.service.d
install -m 0644 "$adir/box/aetherd-box.conf" /etc/systemd/system/aetherd.service.d/box.conf
install -m 0644 "$adir/box/radiopost-panel.service" "$adir/box/aether-box.service" /etc/systemd/system/
install -D -m 0644 "$adir/box/70-aether-box.rules" /etc/udev/rules.d/70-aether-box.rules
udevadm control --reload 2>/dev/null || true
udevadm trigger --subsystem-match=hidraw 2>/dev/null || true

if [ -n "${AETHER_BOX_PASSCODE:-}" ]; then
  install -d -o aether-box -g aether-box -m 0700 "$STATE"
  printf '%s\n' "$AETHER_BOX_PASSCODE" | /usr/local/bin/aether-box passcode --settings "$STATE/box.json" >/dev/null
  chown aether-box:aether-box "$STATE/box.json"
fi

# the box's own Wi-Fi network, for when no known one is in range: NetworkManager joins a known
# network it can see first, since a lower priority loses to any network in range
wifi_note=""
if [ $first_run = 1 ] && command -v nmcli >/dev/null && ! nmcli -t -f NAME connection show | grep -qx aether-box-ap; then
  wifi_pass=$(python3 -c 'import secrets, string; a = string.ascii_lowercase + string.digits; print("".join(secrets.choice(a) for _ in range(12)))')
  nmcli connection add type wifi ifname wlan0 con-name aether-box-ap autoconnect yes \
    ssid "Aether-$AETHER_BOX_CALLSIGN" mode ap 802-11-wireless.band bg ipv4.method shared \
    wifi-sec.key-mgmt wpa-psk wifi-sec.psk "$wifi_pass" connection.autoconnect-priority -100 >/dev/null
  printf 'Wi-Fi network: Aether-%s\nPassword: %s\n' "$AETHER_BOX_CALLSIGN" "$wifi_pass" >"$STATE/wifi.txt"
  chmod 0600 "$STATE/wifi.txt"
  wifi_note="The box's own Wi-Fi network: Aether-$AETHER_BOX_CALLSIGN, password $wifi_pass (kept in $STATE/wifi.txt)."
fi

# a Pi still called raspberrypi becomes aether-box, so the phone finds it at aether-box.local
if [ "$(hostname)" = raspberrypi ]; then
  hostnamectl set-hostname aether-box 2>/dev/null || hostname aether-box
  sed -i 's/\braspberrypi\b/aether-box/g' /etc/hosts
fi

systemctl daemon-reload
systemctl enable --now aetherd radiopost-panel aether-box >/dev/null

say ""
say "The Aether box is running."
say "  On the phone, in Safari: http://$(hostname).local/  (on the box's own network: http://10.42.0.1/)"
say "  Mail (RadioPost) is on port 8080 of the same address; the box's page links both."
[ -n "$wifi_note" ] && say "  $wifi_note"
[ $first_run = 1 ] && say "  Sign in with the passcode you chose, then set the radio up in Aether's Setup."
say "  Run this command again to update."
