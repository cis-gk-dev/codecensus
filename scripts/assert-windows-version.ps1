# Fails unless a Windows executable carries the expected version resource.
#
#   ./assert-windows-version.ps1 -Path codecensus.exe -ProductName Codecensus -Version 0.1.0
#
# SignPath Foundation requires the product name and the product version of every
# signed file to be enforced (docs/code-signing-policy.md), so CI reads them back
# from the built files with (Get-Item).VersionInfo before anything is submitted.
# The text FileVersion and ProductVersion must equal Version, and the numeric
# file version must equal its major.minor.patch.
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Path,
  [Parameter(Mandatory)][string]$ProductName,
  [Parameter(Mandatory)][string]$Version
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

if ($Version -notmatch '^(\d+)\.(\d+)\.(\d+)') { throw "Version '$Version' does not start with major.minor.patch" }
$expectedNumeric = "$($Matches[1]).$($Matches[2]).$($Matches[3])"

$file = Get-Item $Path
$info = $file.VersionInfo
$actualNumeric = "$($info.FileMajorPart).$($info.FileMinorPart).$($info.FileBuildPart)"
$problems = @()
if ($info.ProductName -ne $ProductName) { $problems += "ProductName is '$($info.ProductName)', expected '$ProductName'" }
if ($info.ProductVersion -ne $Version) { $problems += "ProductVersion is '$($info.ProductVersion)', expected '$Version'" }
if ($info.FileVersion -ne $Version) { $problems += "FileVersion is '$($info.FileVersion)', expected '$Version'" }
if ($actualNumeric -ne $expectedNumeric) { $problems += "numeric file version is '$actualNumeric', expected '$expectedNumeric'" }

Write-Host "$($file.Name): ProductName='$($info.ProductName)' ProductVersion='$($info.ProductVersion)' FileVersion='$($info.FileVersion)' numeric=$actualNumeric"
if ($problems) { throw "$($file.Name) has the wrong version resource: $($problems -join '; ')" }
