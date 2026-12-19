# Fails unless a Windows executable carries the expected version resource.
#
#   ./assert-windows-version.ps1 -Path codecensus.exe -ProductName Codecensus -Version 0.1.0
#
# SignPath Foundation requires the product name and the product version of every
# signed file to be enforced (docs/code-signing-policy.md), so CI reads them back
# from the built files with (Get-Item).VersionInfo before anything is submitted.
# The text FileVersion and ProductVersion must equal Version, and the numeric
# file version must equal its major.minor.patch.
#
# Inno Setup pads the version strings of the installers it builds with trailing
# spaces (the CI log showed ProductName 'Codecensus' followed by dozens of spaces), so the installer
# needs -TrimTrailingSpaces. Every other file must match exactly.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Path,
  [Parameter(Mandatory)][string]$ProductName,
  [Parameter(Mandatory)][string]$Version,
  [switch]$TrimTrailingSpaces
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "Version '$Version' does not start with major.minor.patch" }
$expectedNumeric = "$($Matches[1]).$($Matches[2]).$($Matches[3])"

$file = Get-Item $Path
$info = $file.VersionInfo
$actualNumeric = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart)"
function Read-Field([string]$value) { if ($TrimTrailingSpaces) { $value.TrimEnd(' ') } else { $value } }
$productName = Read-Field $info.ProductName
$productVersion = Read-Field $info.ProductVersion
$fileVersion = Read-Field $info.FileVersion
$problems = @()
if ($productName -ne $ProductName) { $problems += "ProductName is '$productName', expected '$ProductName'" }
if ($productVersion -ne $Version) { $problems += "ProductVersion is '$productVersion', expected '$Version'" }
if ($fileVersion -ne $Version) { $problems += "FileVersion is '$fileVersion', expected '$Version'" }
if ($actualNumeric -ne $expectedNumeric) { $problems += "numeric file version is '$actualNumeric', expected '$expectedNumeric'" }

Write-Host "$($file.Name): ProductName='$productName' ProductVersion='$productVersion' FileVersion='$fileVersion' numeric=$actualNumeric"
if ($problems) { throw "$($file.Name) has the wrong version resource: $($problems -join '; ')" }
