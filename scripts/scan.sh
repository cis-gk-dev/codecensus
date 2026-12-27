#!/bin/sh
# Download and verify CodeCensus, then scan a folder on this computer.
# This launcher does not upload the report.
set -eu
umask 077

main() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)
      tool=jq-macos-arm64
      tool_sha=2d75340ba57a4b4b4c8708a21c2dc8e958a48aaa8bba13b27f77f6e4c0eca07e
      build=aarch64-apple-darwin
      sha=e3fc89fcc4b75c57a35e82a87bd28bc9c1b672c7dd70e3080da001551e795bf8 ;;
    Darwin-x86_64)
      tool=jq-macos-amd64
      tool_sha=e94b266e3c26690550006abe63152b782280f4e14374accdf04cbde844f00bc0
      build=x86_64-apple-darwin
      sha=7bd430431f9750d6f869259243a78929d46911e052264c74037952d835677939 ;;
    Linux-x86_64)
      tool=jq-linux-amd64
      tool_sha=b1c22172dd303f3be49e935aa56aa48a8b7a46e0bc838b4997d3bb451495870f
      build=x86_64-unknown-linux-musl
      sha=0837909ad0a0a4cb315a45be24aa57b381e4b8ad4e317f8a03340f1338146c7b ;;
    *) echo "この機種には対応していません。"; exit 1 ;;
  esac
  work=$(mktemp -d /tmp/codecensus.XXXXXXXX)
  trap 'rm -rf -- "$work"' EXIT
  cd "$work"
  echo "CodeCensus と jq をダウンロードしています…"
  curl -q -fsSL "https://github.com/cis-gk-dev/codecensus/releases/download/v0.2.0/codecensus-$build.tar.xz" -o app.tar.xz
  curl -q -fsSL "https://github.com/jqlang/jq/releases/download/jq-1.8.2/$tool" -o jq
  if [ "$(uname -s)" = Darwin ]; then
    echo "$tool_sha  jq" | shasum -a 256 -c -
    echo "$sha  app.tar.xz" | shasum -a 256 -c -
  else
    echo "$tool_sha  jq" | sha256sum -c -
    echo "$sha  app.tar.xz" | sha256sum -c -
  fi
  chmod 700 ./jq
  tar -xf app.tar.xz
  if [ "$(uname -s)" = Darwin ]; then
    folder=$(osascript -e "POSIX path of (choose folder with prompt \"分析するフォルダーを選択\")")
  elif command -v zenity >/dev/null; then
    folder=$(zenity --file-selection --directory --title="分析するフォルダーを選択")
  elif command -v kdialog >/dev/null; then
    folder=$(kdialog --getexistingdirectory "$HOME")
  else
    printf "分析するフォルダーの絶対パスを入力してください: "
    IFS= read -r folder </dev/tty
  fi
  case "$folder" in /*) test -d "$folder" ;; *) exit 1 ;; esac
  out=$(mktemp -d "$HOME/CodeCensus.XXXXXX")
  "./codecensus-$build/codecensus" scan "$folder" --privacy hashed --out "$out" || test "$?" = 3
  # Keep the original HTML for review. Replace only the JSON, after validation.
  cat > compact.jq <<'FILTER'
# Convert the verified 0.41 hashed report to the 0.42 compact schema.
if .meta.schema_version != "0.41.0" or .meta.privacy != "hashed"
then error("Unexpected input report") else . end
| .coverage.files_total as $total
| if (.coverage.files | length) != $total or (.inventory.files | length) != $total
  then error("Incomplete input lists") else . end
| (reduce (.git.files[].id, (.coverage.files[] | select(.reason != "gitignored") | .id))
    as $id ({}; .[$id] = true)) as $keep
| .coverage.files |= map(select($keep[.id]))
| .inventory.files |= map(select($keep[.id]))
| .coverage.gitignored_files_omitted = ($total - (.coverage.files | length))
| if (.inventory.files | length) != (.coverage.files | length)
     or .coverage.gitignored_files_omitted > (.coverage.skipped.gitignored // 0)
  then error("Inconsistent file counts") else . end
| .meta.schema_version = "0.42.0"
FILTER
  ./jq -ce -f compact.jq "$out/codecensus-report.json" > "$out/.compact.json"
  mv "$out/.compact.json" "$out/codecensus-report.json"
  cd "$HOME"
  echo "$out/codecensus-report.json"
  if [ "$(uname -s)" = Darwin ]; then open "$out"
  elif command -v xdg-open >/dev/null; then xdg-open "$out"
  fi
}

main
