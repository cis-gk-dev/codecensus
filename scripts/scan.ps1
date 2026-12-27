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
  Write-Output (Join-Path $out 'codecensus-report.json')
  Invoke-Item -LiteralPath $out
} finally {
  Remove-Item -LiteralPath $work.FullName -Recurse -Force
}
