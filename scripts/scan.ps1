# Download and verify CodeCensus, then scan a folder on this computer.
# This launcher does not upload the report.
$ErrorActionPreference = 'Stop'
$work = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid()))
try {
  $zip = Join-Path $work.FullName 'app.zip'
  $url = 'https://github.com/cis-gk-dev/codecensus/releases/download/v0.2.0/codecensus-x86_64-pc-windows-msvc.zip'
  Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
  if ((Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne '4187045e6affbcfae3ecc80b96c2a753f3ded8448b16cdf237c1729206bdbf38') {
    throw 'ファイルの照合に失敗しました。'
  }
  Expand-Archive -LiteralPath $zip -DestinationPath $work.FullName
  $jq = Join-Path $work.FullName 'jq.exe'
  Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/jqlang/jq/releases/download/jq-1.8.2/jq-windows-amd64.exe' -OutFile $jq
  if ((Get-FileHash -Algorithm SHA256 -LiteralPath $jq).Hash -ne 'a6fc67fedaf9128a3309a1e2ebb8b986aeccf70122ee46d2cb4849e423f0c627') {
    throw 'jq の照合に失敗しました。'
  }
  Add-Type -AssemblyName System.Windows.Forms
  $dialog = New-Object System.Windows.Forms.FolderBrowserDialog
  $dialog.Description = '分析するフォルダーを選択'
  try {
    if ($dialog.ShowDialog() -ne 'OK') { return }
    $folder = $dialog.SelectedPath
  } finally {
    $dialog.Dispose()
  }
  $out = Join-Path $HOME ('CodeCensus-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
  & (Join-Path $work.FullName 'codecensus.exe') scan $folder --privacy hashed --out $out
  if ($LASTEXITCODE -notin 0, 3) { throw '分析に失敗しました。' }
  $filter = Join-Path $work.FullName 'compact.jq'
  $program = @'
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
'@
  [IO.File]::WriteAllText($filter, $program)
  $json = Join-Path $out 'codecensus-report.json'
  $temp = Join-Path $out '.compact.json'
  # ASCII escapes prevent Windows PowerShell from misreading UTF-8.
  $line = & $jq -ace -f $filter $json
  if ($LASTEXITCODE -ne 0 -or !$line) { throw 'JSONの縮小に失敗しました。' }
  [IO.File]::WriteAllText($temp, $line)
  Move-Item -LiteralPath $temp -Destination $json -Force
  Write-Output $json
  Invoke-Item -LiteralPath $out
} finally {
  Remove-Item -LiteralPath $work.FullName -Recurse -Force
}
