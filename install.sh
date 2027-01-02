#!/bin/sh
# Installs JobHelm for the current user: curl -fsSL <this file> | sh
# Downloads the latest release, checks it, and puts it in ~/.local/bin.
# Set JOBHELM_BIN to use another folder, or JOBHELM_VERSION for a given version.
set -eu

repo="shreejitverma/jobhelm"
bin="${JOBHELM_BIN:-$HOME/.local/bin}"
fail() { echo "JobHelm was not installed: $*" >&2; exit 1; }

command -v curl >/dev/null 2>&1 || fail "this needs curl, which was not found."

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target="macos-arm64" ;;
  Darwin-x86_64) target="macos-x64" ;;
  Linux-x86_64 | Linux-amd64) target="linux-x64" ;;
  Linux-aarch64 | Linux-arm64) target="linux-arm64" ;;
  *) fail "there is no download for this computer yet ($(uname -s) $(uname -m)). See Build it yourself in the README." ;;
esac

if [ -n "${JOBHELM_VERSION:-}" ]; then
  base="https://github.com/$repo/releases/download/$JOBHELM_VERSION"
else
  base="https://github.com/$repo/releases/latest/download"
fi
file="jobhelm-$target.tar.gz"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT INT TERM

echo "Downloading JobHelm..."
curl -fsSL --proto '=https' -o "$work/$file" "$base/$file" || fail "the download did not work. Check your connection, and try again."
curl -fsSL --proto '=https' -o "$work/SHA256SUMS" "$base/SHA256SUMS" || fail "the checksum file could not be downloaded."

want=$(awk -v f="$file" '$2 == f || $2 == "*" f { print $1 }' "$work/SHA256SUMS")
if command -v sha256sum >/dev/null 2>&1; then
  got=$(sha256sum "$work/$file" | awk '{ print $1 }')
else
  got=$(shasum -a 256 "$work/$file" | awk '{ print $1 }')
fi
[ -n "$want" ] && [ "$want" = "$got" ] || fail "the downloaded file is not the one that was published."

tar -xzf "$work/$file" -C "$work" jobhelm || fail "the download could not be unpacked."
# It can be built for a newer system than this one. Find out before anything is replaced.
"$work/jobhelm" --version >/dev/null 2>&1 || fail "the program does not start on this computer. See Build it yourself in the README."
was_here=""
[ ! -e "$bin/jobhelm" ] || was_here=yes
mkdir -p "$bin"
mv -f "$work/jobhelm" "$bin/jobhelm"
chmod 755 "$bin/jobhelm"

echo "JobHelm is installed."
[ -z "$was_here" ] || echo "If JobHelm is open now, quit it in its Settings and start it again. Until then, the earlier version keeps running."
# A shortcut to this program stays as it is, with the data folder or port it was made for.
mac="$HOME/Applications/JobHelm.app/Contents/MacOS/start-jobhelm"
linux="${XDG_DATA_HOME:-$HOME/.local/share}/applications/io.github.shreejitverma.jobhelm.desktop"
if ! grep -qsF "$bin/jobhelm" "$mac" "$linux"; then
  # This is a help and not needed: there may be no desktop here.
  "$bin/jobhelm" shortcut || echo "JobHelm could not be added to your apps, so start it from a terminal."
fi
case ":$PATH:" in
  *":$bin:"*) echo "Start it by typing: jobhelm" ;;
  *) echo "Start it by typing: $bin/jobhelm" ;;
esac
