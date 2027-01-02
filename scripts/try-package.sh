#!/usr/bin/env bash
# Unpacks a release archive and tries the program in it, as someone who just
# downloaded it would. Works in a temporary folder and needs no other computer.
#
#   scripts/try-package.sh jobhelm-macos-arm64.tar.gz
set -euo pipefail

archive=$1
port=${2:-47671}
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml")
work=$(mktemp -d)
server=""

clean_up() {
  if [ -n "$server" ]; then kill "$server" 2>/dev/null || true; fi
  rm -rf "$work" || true
}
trap clean_up EXIT

fail() {
  echo "$archive: $1" >&2
  exit 1
}

mkdir "$work/unpacked"
case "$archive" in
  *.zip) 7z x -bd -y "-o$work/unpacked" "$archive" >/dev/null ;;
  *) tar -xzf "$archive" -C "$work/unpacked" ;;
esac
for file in LICENSE README.md THIRD_PARTY.md COPYRIGHT-ESDB.txt licenses.txt; do
  [ -s "$work/unpacked/$file" ] || fail "$file is missing"
done
program="$work/unpacked/jobhelm"
if [ -f "$program.exe" ]; then program="$program.exe"; fi
[ -x "$program" ] || fail "there is no program in it"

# Windows does not come with this library, and the computers that build JobHelm have it.
if grep -qiaF vcruntime140 "$program"; then fail "it needs VCRUNTIME140.dll, which a new PC does not have"; fi

# A Mac with an Apple chip needs Rosetta for the Intel build.
if [ "$(uname -s)" = Darwin ] && grep -q x86_64 <<<"$(file "$program")" && ! arch -x86_64 /usr/bin/true 2>/dev/null; then
  echo "::warning::$archive was packaged but NOT run: this Mac has no Rosetta."
  exit 0
fi

said=$("$program" --version)
[ "$said" = "jobhelm $version" ] || fail "it says it is \"$said\", not version $version"
"$program" licenses >"$work/licenses"
for file in THIRD_PARTY.md COPYRIGHT-ESDB.txt licenses.txt; do
  title=$(head -n 1 "$work/unpacked/$file" | tr -d '\r')
  grep -qF "$title" "$work/licenses" || fail "\"jobhelm licenses\" leaves out $file"
done

"$program" --data-dir "$work/data" --port "$port" --no-open >"$work/log" 2>&1 &
server=$!
address="http://127.0.0.1:$port"
for _ in $(seq 100); do
  if curl -fs "$address/api/health" >"$work/health" 2>/dev/null; then break; fi
  kill -0 "$server" 2>/dev/null || { cat "$work/log" >&2; fail "it stopped by itself"; }
  sleep 0.1
done
grep -q '"app":"jobhelm"' "$work/health" || { cat "$work/log" >&2; fail "it did not answer on $address"; }
curl -fs "$address/" >"$work/page"
grep -q '<div id="root">' "$work/page" || fail "the web app is not in it"
curl -fs "$address/api/overview" >/dev/null || fail "it cannot use its data folder"

curl -fs -X POST -H 'X-JobHelm: 1' -H 'Content-Type: application/json' -d '{}' "$address/api/quit" ||
  fail "it did not accept Quit"
code=0
wait "$server" || code=$?
server=""
[ "$code" = 0 ] || { cat "$work/log" >&2; fail "it ended with an error ($code)"; }
echo "$archive works: $said"
