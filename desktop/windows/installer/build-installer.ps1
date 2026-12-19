# Builds the Windows installer from a finished `flutter build windows --release`.
#
#   ./build-installer.ps1 -Version 0.1.0 `
#       -AppDir ..\..\build\windows\x64\runner\Release -OutDir out
#
# Stages AppDir with the Visual C++ runtime DLLs (so a clean machine needs no
# redistributable), compiles codecensus.iss with Inno Setup, and writes
# codecensus-desktop-setup-<Version>-x64.exe into OutDir. It does not sign or
# checksum anything; the release workflow does that, see
# docs/desktop-windows-installer.md.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][string]$AppDir,
  [Parameter(Mandatory)][string]$OutDir
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Inno's version resource needs four numbers; the text version keeps the rest.
if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "Version '$Version' does not start with major.minor.patch" }
$versionNumeric = "$($Matches[1]).$($Matches[2]).$($Matches[3]).0"

$AppDir = (Resolve-Path $AppDir).Path
foreach ($required in 'codecensus_desktop.exe', 'codecensus.exe', 'flutter_windows.dll') {
  if (-not (Test-Path (Join-Path $AppDir $required))) {
    throw "$required is missing from $AppDir; run flutter build windows --release first"
  }
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
$stage = Join-Path $OutDir 'stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
Copy-Item -Recurse $AppDir $stage

# App-local Visual C++ runtime, as the Flutter Windows docs describe. The
# runner has Visual Studio, so the DLLs come from its Redist folder.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
$vsPath = & $vswhere -latest -products '*' -property installationPath
if (-not $vsPath) { throw 'Visual Studio not found, cannot locate the Visual C++ runtime' }
$crtDir = Get-ChildItem (Join-Path $vsPath 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT') -Directory |
  Sort-Object FullName | Select-Object -Last 1
if (-not $crtDir) { throw "no x64 Microsoft.VC*.CRT folder under $vsPath" }
foreach ($dll in 'msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll') {
  Copy-Item (Join-Path $crtDir.FullName $dll) $stage
}
Write-Host "Visual C++ runtime from $($crtDir.FullName)"

# Inno Setup: use the installed copy, or install the pinned version.
$innoVersion = '6.4.3'
function Find-Iscc {
  foreach ($root in ${env:ProgramFiles(x86)}, $env:ProgramFiles, (Join-Path $env:LOCALAPPDATA 'Programs')) {
    $candidate = Join-Path $root 'Inno Setup 6\ISCC.exe'
    if (Test-Path $candidate) { return $candidate }
  }
}
$iscc = Find-Iscc
if (-not $iscc) {
  choco install innosetup --version $innoVersion --yes --no-progress
  if ($LASTEXITCODE -ne 0) { throw "choco install innosetup failed ($LASTEXITCODE)" }
  $iscc = Find-Iscc
  if (-not $iscc) { throw 'ISCC.exe not found after installing Inno Setup' }
}
Write-Host "Inno Setup: $iscc"

& $iscc "/DAppVersion=$Version" "/DAppVersionNumeric=$versionNumeric" "/DSourceDir=$stage" "/DOutputDir=$OutDir" (Join-Path $PSScriptRoot 'codecensus.iss')
if ($LASTEXITCODE -ne 0) { throw "ISCC failed ($LASTEXITCODE)" }
Remove-Item -Recurse -Force $stage

$setup = Get-Item (Join-Path $OutDir "codecensus-desktop-setup-$Version-x64.exe")
Write-Host "Built $($setup.FullName) ($([math]::Round($setup.Length / 1MB, 1)) MB)"
