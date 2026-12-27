#!/bin/sh
# Download and verify CodeCensus, then scan a folder on this computer.
# This launcher does not upload the report.
set -eu
umask 077

main() {
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64)
      build=aarch64-apple-darwin
      sha=e3fc89fcc4b75c57a35e82a87bd28bc9c1b672c7dd70e3080da001551e795bf8 ;;
    Darwin-x86_64)
      build=x86_64-apple-darwin
      sha=7bd430431f9750d6f869259243a78929d46911e052264c74037952d835677939 ;;
    Linux-x86_64)
      build=x86_64-unknown-linux-musl
      sha=0837909ad0a0a4cb315a45be24aa57b381e4b8ad4e317f8a03340f1338146c7b ;;
    *) echo "この機種には対応していません。"; exit 1 ;;
  esac
  work=$(mktemp -d /tmp/codecensus.XXXXXXXX)
  trap 'rm -rf -- "$work"' EXIT
  cd "$work"
  echo "CodeCensus をダウンロードしています…"
  curl -q -fsSL "https://github.com/cis-gk-dev/codecensus/releases/download/v0.2.0/codecensus-$build.tar.xz" -o app.tar.xz
  if [ "$(uname -s)" = Darwin ]; then
    echo "$sha  app.tar.xz" | shasum -a 256 -c -
  else
    echo "$sha  app.tar.xz" | sha256sum -c -
  fi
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
  cd "$HOME"
  echo "$out/codecensus-report.json"
  if [ "$(uname -s)" = Darwin ]; then open "$out"
  elif command -v xdg-open >/dev/null; then xdg-open "$out"
  fi
}

main
