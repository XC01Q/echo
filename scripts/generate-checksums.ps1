<#
.SYNOPSIS
Generates SHA256SUMS.txt for Windows release artifacts in standard sha256sum format.

.DESCRIPTION
Computes SHA-256 hashes for all matching files in -ArtifactDir (excluding the output
checksum file itself) and writes lowercase hex digests formatted as:
<hash>  <filename>
using UTF-8 without BOM and LF line endings for compatibility with `sha256sum -c`.
#>
[CmdletBinding()]
param(
    [Parameter()]
    [string]$ArtifactDir = ".",

    [Parameter()]
    [string]$OutputFile = "SHA256SUMS.txt",

    [Parameter()]
    [string[]]$Include = @("*.exe", "*.msi", "*.zip", "*.AppImage")
)

$ErrorActionPreference = "Stop"

$resolvedDir = (Resolve-Path -Path $ArtifactDir).Path
$outputDirComponent = [System.IO.Path]::GetDirectoryName($OutputFile)
$outputPath = if ([System.IO.Path]::IsPathRooted($OutputFile)) {
    $OutputFile
} elseif (-not [string]::IsNullOrEmpty($outputDirComponent)) {
    [System.IO.Path]::GetFullPath((Join-Path -Path (Get-Location).Path -ChildPath $OutputFile))
} else {
    Join-Path -Path $resolvedDir -ChildPath $OutputFile
}
$parentDir = [System.IO.Path]::GetDirectoryName($outputPath)
if (-not [string]::IsNullOrEmpty($parentDir) -and -not (Test-Path $parentDir)) {
    New-Item -ItemType Directory -Force -Path $parentDir | Out-Null
}
$outputFileName = [System.IO.Path]::GetFileName($outputPath)

$files = Get-ChildItem -Path $resolvedDir -File |
    Where-Object {
        $name = $_.Name
        if ($name -eq $outputFileName) { return $false }
        foreach ($pattern in $Include) {
            if ($name -like $pattern) { return $true }
        }
        return $false
    } |
    Sort-Object -Property Name

if (-not $files -or $files.Count -eq 0) {
    throw "No release artifacts found in '$resolvedDir' matching: $($Include -join ', ')"
}

$lines = foreach ($file in $files) {
    $hash = (Get-FileHash -Path $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($file.Name)"
}

$content = ($lines -join "`n") + "`n"
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
[System.IO.File]::WriteAllText($outputPath, $content, $utf8NoBom)

Write-Host "Wrote $($lines.Count) SHA-256 checksum(s) to $outputPath"
