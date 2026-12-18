# CI approximation of the clean-machine test for the Windows installer.
#
# Installs silently into a directory that does not exist yet, then, with
# Windows Firewall blocking outbound traffic for the installed app and scanner
# and logging every dropped packet:
#   - scans a fixture with the installed scanner and compares it with a scan by
#     the CLI release's own codecensus.exe,
#   - starts the installed app and checks it stays up with no network sockets,
#   - starts the app with the scanner missing and with a scanner that is not
#     codecensus, and checks it does not crash,
#   - asserts the firewall log has no dropped outbound packet from any of them,
#   - uninstalls and checks the folder is gone.
# A copy of curl.exe under a blocked path is the positive control: it must
# produce a DROP entry, so an empty log means "no attempts", not "no logging".
#
# It needs an administrator (netsh, New-NetFirewallRule) and changes the
# firewall of the machine it runs on. Run it on a disposable CI runner or VM.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Installer,
  [Parameter(Mandatory)][string]$InstallDir,
  [Parameter(Mandatory)][string]$Fixture,
  [Parameter(Mandatory)][string]$ExpectedVersion,
  [Parameter(Mandatory)][string]$ReleaseScanner,
  [Parameter(Mandatory)][string]$WorkDir
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$InstallDir = [IO.Path]::GetFullPath($InstallDir)
$WorkDir = [IO.Path]::GetFullPath($WorkDir)

$ruleGroup = 'codecensus-offline-test'
$fwLog = Join-Path $env:SystemRoot 'System32\LogFiles\Firewall\pfirewall.log'

function Step([string]$message) { Write-Host "`n=== $message" }
function Assert([bool]$condition, [string]$message) { if (-not $condition) { throw "FAILED: $message" } }

function Invoke-Native([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw "$exe exited with $LASTEXITCODE" }
}

function Read-FirewallLog {
  $stream = [IO.File]::Open($fwLog, 'Open', 'Read', 'ReadWrite,Delete')
  $reader = [IO.StreamReader]::new($stream)
  try { $reader.ReadToEnd() -split "`r?`n" | Where-Object { $_ } } finally { $reader.Dispose() }
}

function Get-OutboundDrops { @(Read-FirewallLog | Where-Object { $_ -match ' DROP .* SEND\s*$' }) }

function Start-AppFor([string]$exe, [int]$seconds) {
  $process = Start-Process -FilePath $exe -PassThru
  try {
    Start-Sleep -Seconds $seconds
    Assert (-not $process.HasExited) "$exe exited with $($process.ExitCode) within $seconds s"
    $process.Refresh()
    Write-Host "$exe is running, main window handle $($process.MainWindowHandle)"
    $sockets = @(Get-NetTCPConnection -OwningProcess $process.Id -ErrorAction SilentlyContinue |
        Where-Object { $_.RemoteAddress -notin '127.0.0.1', '::1', '0.0.0.0', '::' })
    Assert ($sockets.Count -eq 0) "$exe holds non-loopback TCP connections: $($sockets | Out-String)"
  } finally {
    if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
  }
}

$app = Join-Path $InstallDir 'codecensus_desktop.exe'
$scanner = Join-Path $InstallDir 'codecensus.exe'
$probeDir = Join-Path $WorkDir 'probe'
$probe = Join-Path $probeDir 'curl-probe.exe'

try {
  Step 'Install silently into a fresh folder'
  Assert (-not (Test-Path $InstallDir)) "$InstallDir already exists"
  $install = Start-Process -FilePath $Installer -Wait -PassThru -ArgumentList @(
    '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/SP-',
    "/DIR=`"$InstallDir`"", "/LOG=`"$(Join-Path $WorkDir 'install.log')`"")
  Assert ($install.ExitCode -eq 0) "installer exited with $($install.ExitCode)"
  foreach ($file in 'codecensus_desktop.exe', 'codecensus.exe', 'flutter_windows.dll',
      'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll',
      'data\icudtl.dat', 'data\app.so', 'data\flutter_assets\AssetManifest.bin', 'unins000.exe') {
    Assert (Test-Path (Join-Path $InstallDir $file)) "$file missing from the install"
  }

  Step 'Installed scanner is the CLI release binary'
  $installedHash = (Get-FileHash -Algorithm SHA256 $scanner).Hash
  $releaseHash = (Get-FileHash -Algorithm SHA256 $ReleaseScanner).Hash
  Assert ($installedHash -eq $releaseHash) "installed codecensus.exe $installedHash differs from the release's $releaseHash"
  $versionLine = (& $scanner version | Select-Object -First 1)
  Assert ($versionLine -eq "codecensus $ExpectedVersion") "version line is '$versionLine', expected 'codecensus $ExpectedVersion'"

  Step 'Reference scan with the CLI release binary (before blocking)'
  $refOut = Join-Path $WorkDir 'reference'
  Invoke-Native $ReleaseScanner @('scan', $Fixture, '--privacy', 'hashed', '--out', $refOut)
  $ref = Get-Content -Raw (Join-Path $refOut 'codecensus-report.json') | ConvertFrom-Json

  Step 'Block outbound traffic and log drops'
  Invoke-Native netsh @('advfirewall', 'set', 'allprofiles', 'state', 'on')
  Invoke-Native netsh @('advfirewall', 'set', 'allprofiles', 'logging', 'filename', $fwLog)
  Invoke-Native netsh @('advfirewall', 'set', 'allprofiles', 'logging', 'maxfilesize', '16384')
  Invoke-Native netsh @('advfirewall', 'set', 'allprofiles', 'logging', 'droppedconnections', 'enable')
  New-Item -ItemType Directory -Force $probeDir | Out-Null
  Copy-Item (Join-Path $env:SystemRoot 'System32\curl.exe') $probe
  foreach ($program in $app, $scanner, $probe) {
    New-NetFirewallRule -DisplayName "$ruleGroup $(Split-Path -Leaf $program)" -Group $ruleGroup `
      -Direction Outbound -Action Block -Program $program -Profile Any | Out-Null
  }

  Step 'Positive control: the blocked probe must fail and appear in the log'
  & $probe --silent --max-time 10 --output NUL http://1.1.1.1/
  Assert ($LASTEXITCODE -ne 0) 'the blocked probe reached the network'
  $deadline = (Get-Date).AddSeconds(90)
  do {
    $control = @(Get-OutboundDrops | Where-Object { $_ -match ' DROP TCP \S+ 1\.1\.1\.1 ' })
    if ($control.Count -gt 0) { break }
    Start-Sleep -Seconds 3
  } while ((Get-Date) -lt $deadline)
  Assert ($control.Count -gt 0) "no DROP entry for the blocked probe in $fwLog; the firewall log cannot show attempts"
  Write-Host "control: $($control.Count) DROP entries, for example: $($control[0])"
  Start-Sleep -Seconds 5
  $baseline = @(Get-OutboundDrops).Count

  Step 'Scan the fixture with the installed scanner'
  $out = Join-Path $WorkDir 'installed-scan'
  Invoke-Native $scanner @('scan', $Fixture, '--privacy', 'hashed', '--out', $out)
  $report = Get-Content -Raw (Join-Path $out 'codecensus-report.json') | ConvertFrom-Json
  Assert (Test-Path (Join-Path $out 'codecensus-report.html')) 'HTML report missing'
  Assert ($report.meta.collector_version -eq $ExpectedVersion) "report collector_version is $($report.meta.collector_version)"
  Assert ($report.coverage.files_total -gt 0) 'report counts no files'
  Assert ($report.coverage.files_total -eq $ref.coverage.files_total) 'files_total differs from the reference scan'
  Assert (($report.inventory.totals | ConvertTo-Json -Compress) -eq ($ref.inventory.totals | ConvertTo-Json -Compress)) 'inventory totals differ from the reference scan'
  Write-Host "installed scanner: $($report.coverage.files_total) files, totals $($report.inventory.totals | ConvertTo-Json -Compress)"

  Step 'Start the installed app'
  Start-AppFor $app 10

  Step 'The app survives a missing scanner and a wrong scanner'
  $missing = Join-Path $WorkDir 'degraded-missing'
  Copy-Item -Recurse $InstallDir $missing
  Remove-Item (Join-Path $missing 'codecensus.exe')
  Start-AppFor (Join-Path $missing 'codecensus_desktop.exe') 8
  $wrong = Join-Path $WorkDir 'degraded-wrong'
  Copy-Item -Recurse $InstallDir $wrong
  Copy-Item (Join-Path $env:SystemRoot 'System32\whoami.exe') (Join-Path $wrong 'codecensus.exe') -Force
  Start-AppFor (Join-Path $wrong 'codecensus_desktop.exe') 8

  Step 'No outbound packet was dropped for the app or the scanner'
  Start-Sleep -Seconds 10
  $drops = @(Get-OutboundDrops)
  $new = @($drops | Select-Object -Skip $baseline)
  Assert ($new.Count -eq 0) "outbound drops after the control: $($new -join "`n")"
  Write-Host "firewall log: 0 outbound drops from the app and scanner; control produced $($control.Count)"

  Step 'Uninstall'
  Invoke-Native (Join-Path $InstallDir 'unins000.exe') @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')
  $deadline = (Get-Date).AddSeconds(60)
  while ((Test-Path $app) -and (Get-Date) -lt $deadline) { Start-Sleep -Seconds 2 }
  Assert (-not (Test-Path $app)) 'uninstall left codecensus_desktop.exe behind'
  Write-Host 'Installer test passed.'
} finally {
  Get-NetFirewallRule -Group $ruleGroup -ErrorAction SilentlyContinue | Remove-NetFirewallRule
  Get-Process codecensus_desktop, codecensus -ErrorAction SilentlyContinue | Stop-Process -Force
}
