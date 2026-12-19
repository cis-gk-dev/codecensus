# CI approximation of the clean-machine test for the Windows installer.
#
# Installs silently into a directory that does not exist yet, then, with
# Windows Firewall blocking outbound traffic for the installed app and scanner,
# and the Windows Filtering Platform auditing every blocked connection (Security
# event 5157, which names the program):
#   - scans a fixture with the installed scanner and compares it with a scan by
#     the CLI release's own codecensus.exe,
#   - starts the installed app and checks it stays up with no network sockets,
#   - starts the app with the scanner missing and with a scanner that is not
#     codecensus, and checks it does not crash,
#   - asserts no blocked-connection event was recorded for any of them,
#   - uninstalls and checks the folder is gone.
# A copy of curl.exe under a blocked path is the positive control: it must
# produce a 5157 event, so an empty audit means "no attempts", not "no auditing".
#
# With -ExpectSigned the installer, the installed app and the installed scanner
# must carry a Valid Authenticode signature from SignPath Foundation (see
# docs/code-signing-policy.md). Without it they must be unsigned, so a build
# that was meant to be signed cannot pass as an unsigned one.
#
# It needs an administrator (auditpol, New-NetFirewallRule) and changes the
# firewall and audit policy of the machine it runs on. Run it on a disposable CI runner or VM.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Installer,
  [Parameter(Mandatory)][string]$InstallDir,
  [Parameter(Mandatory)][string]$Fixture,
  [Parameter(Mandatory)][string]$ExpectedVersion,
  [Parameter(Mandatory)][string]$ReleaseScanner,
  [Parameter(Mandatory)][string]$WorkDir,
  [bool]$ExpectSigned = $false
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$InstallDir = [IO.Path]::GetFullPath($InstallDir)
$WorkDir = [IO.Path]::GetFullPath($WorkDir)

$ruleGroup = 'codecensus-offline-test'
# Audit subcategory "Filtering Platform Connection", by GUID so locale does not matter.
$auditSubcategory = '{0CCE9226-69AE-11D9-BED3-505054503030}'

function Step([string]$message) { Write-Host "`n=== $message" }
function Assert([bool]$condition, [string]$message) { if (-not $condition) { throw "FAILED: $message" } }

function Assert-Signature([string]$path) {
  $signature = Get-AuthenticodeSignature $path
  $name = Split-Path -Leaf $path
  if ($ExpectSigned) {
    Assert ($signature.Status -eq 'Valid') "$name Authenticode status is $($signature.Status), expected Valid"
    $subject = $signature.SignerCertificate.Subject
    Assert ($subject -like '*SignPath Foundation*') "$name is signed by '$subject', expected SignPath Foundation"
    Write-Host "$name is signed by $subject"
  } else {
    Assert ($signature.Status -eq 'NotSigned') "$name Authenticode status is $($signature.Status), expected NotSigned because signing is not configured"
    Write-Host "$name is unsigned (signing is not configured)"
  }
}

function Invoke-Native([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw "$exe exited with $LASTEXITCODE" }
}

# Connections the firewall blocked since $auditStart: one object per 5157 event.
function Get-BlockedConnections {
  $records = @(Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5157; StartTime = $auditStart } -ErrorAction SilentlyContinue)
  foreach ($record in $records) {
    $data = @{}
    foreach ($item in ([xml]$record.ToXml()).Event.EventData.Data) { $data[$item.Name] = $item.'#text' }
    [pscustomobject]@{
      Time = $record.TimeCreated
      Application = $data['Application']
      Destination = "$($data['DestAddress']):$($data['DestPort'])"
      Direction = $data['Direction']
    }
  }
}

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
  Step 'Check the installer signature'
  Assert-Signature $Installer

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

  Step 'Check the installed app and scanner signatures'
  Assert-Signature $app
  Assert-Signature $scanner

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

  Step 'Block outbound traffic and audit blocked connections'
  Invoke-Native netsh @('advfirewall', 'set', 'allprofiles', 'state', 'on')
  Invoke-Native auditpol @('/set', "/subcategory:$auditSubcategory", '/failure:enable')
  $auditStart = Get-Date
  New-Item -ItemType Directory -Force $probeDir | Out-Null
  Copy-Item (Join-Path $env:SystemRoot 'System32\curl.exe') $probe
  foreach ($program in $app, $scanner, $probe) {
    New-NetFirewallRule -DisplayName "$ruleGroup $(Split-Path -Leaf $program)" -Group $ruleGroup `
      -Direction Outbound -Action Block -Program $program -Profile Any | Out-Null
  }

  Step 'Positive control: the blocked probe must fail and be audited'
  & $probe --silent --max-time 10 --output NUL http://1.1.1.1/
  Assert ($LASTEXITCODE -ne 0) 'the blocked probe reached the network'
  $deadline = (Get-Date).AddSeconds(60)
  do {
    $control = @(Get-BlockedConnections | Where-Object { $_.Application -like '*curl-probe.exe' })
    if ($control.Count -gt 0) { break }
    Start-Sleep -Seconds 2
  } while ((Get-Date) -lt $deadline)
  if ($control.Count -eq 0) {
    auditpol /get "/subcategory:$auditSubcategory"
    Get-NetFirewallRule -Group $ruleGroup | Format-Table DisplayName, Enabled, Direction, Action
    Write-Host "all 5157 events since the start: $(@(Get-BlockedConnections).Count)"
  }
  Assert ($control.Count -gt 0) 'no 5157 event for the blocked probe; the audit cannot show attempts'
  Write-Host "control: $($control.Count) blocked-connection events, for example: $($control[0] | Out-String)"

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

  Step 'No connection was blocked for the app or the scanner'
  Start-Sleep -Seconds 5
  $others = @(Get-BlockedConnections | Where-Object { $_.Application -notlike '*curl-probe.exe' })
  Assert ($others.Count -eq 0) "blocked connection attempts after the control: $($others | Out-String)"
  Write-Host "audit: 0 blocked connections from the app and scanner; the control produced $($control.Count)"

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
