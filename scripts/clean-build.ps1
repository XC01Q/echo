<#
.SYNOPSIS
    Safely clean Echo AI build artifacts (target/, dist/, .vite/) to reclaim disk space.

.DESCRIPTION
    Supports both PowerShell-style (-DryRun, -DebugOnly, -IncrementalOnly, -All, -Force, -Help)
    and POSIX-style (--dry-run, --debug-only, --incremental-only, --all, --force, -h, --help) flags.

    Default mode (no mode flags) cleans target/debug only, preserving target/release and installers.
#>
[CmdletBinding()]
param(
    [switch]$DryRun,
    [switch]$DebugOnly,
    [switch]$IncrementalOnly,
    [switch]$All,
    [switch]$Force,
    [Alias('h')]
    [switch]$Help,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$RemainingArgs
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

function Show-Usage {
    Write-Output @"
Usage: clean-build.ps1 [OPTIONS]

Modes (mutually exclusive; default is -DebugOnly / --debug-only):
  -DebugOnly, --debug-only             Clean target/debug only (preserves target/release)
  -IncrementalOnly, --incremental-only Clean target/debug/incremental and target/release/incremental
  -All, --all                          Clean target/, dist/, and .vite/

Options:
  -DryRun, --dry-run                   Show what would be deleted and disk space freed without deleting
  -Force, --force                      Skip [y/N] confirmation prompt
  -Help, -h, --help                    Show this help message and exit
"@
}

# Parse POSIX-style arguments if passed
if ($null -ne $RemainingArgs) {
    foreach ($arg in $RemainingArgs) {
        switch ($arg) {
            '--dry-run'          { $DryRun = $true }
            '--debug-only'       { $DebugOnly = $true }
            '--incremental-only' { $IncrementalOnly = $true }
            '--all'              { $All = $true }
            '--force'            { $Force = $true }
            '--help'             { $Help = $true }
            '-h'                 { $Help = $true }
            default {
                Write-Error "Unknown argument: '$arg'. Run with --help for usage."
                exit 1
            }
        }
    }
}

if ($Help) {
    Show-Usage
    exit 0
}

# Reject conflicting mode combinations
$modeCount = 0
if ($DebugOnly)       { $modeCount++ }
if ($IncrementalOnly) { $modeCount++ }
if ($All)             { $modeCount++ }

if ($modeCount -gt 1) {
    Write-Error "Conflicting mode flags specified. Choose at most one of: -DebugOnly (--debug-only), -IncrementalOnly (--incremental-only), or -All (--all)."
    exit 1
}

# Resolve and verify repository root
$repoRootRaw = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($repoRootRaw) -or -not (Test-Path -LiteralPath $repoRootRaw -PathType Container)) {
    Write-Error "Failed to resolve repository root from script location '$PSScriptRoot'."
    exit 1
}
$repoRoot = (Resolve-Path -LiteralPath $repoRootRaw).Path

$cargoTomlPath = Join-Path $repoRoot 'Cargo.toml'
$tauriConfPath = Join-Path $repoRoot 'src-tauri\tauri.conf.json'

if (-not (Test-Path -LiteralPath $cargoTomlPath -PathType Leaf) -or
    -not (Test-Path -LiteralPath $tauriConfPath -PathType Leaf)) {
    Write-Error "Safety check failed: '$repoRoot' does not contain both Cargo.toml and src-tauri/tauri.conf.json."
    exit 1
}

# Allowed relative target paths (never touch source, docs, user-data, or release-artifacts)
$allowedTargets = @(
    'target',
    'target\debug',
    'target\debug\incremental',
    'target\release\incremental',
    'dist',
    '.vite'
)

if ($All) {
    $modeName = 'All (target, dist, .vite)'
    $selectedRelTargets = @('target', 'dist', '.vite')
} elseif ($IncrementalOnly) {
    $modeName = 'IncrementalOnly (target/debug/incremental, target/release/incremental)'
    $selectedRelTargets = @('target\debug\incremental', 'target\release\incremental')
} else {
    $modeName = 'DebugOnly (target/debug)'
    $selectedRelTargets = @('target\debug')
}

function Format-ByteSize {
    param([long]$Bytes)
    if ($Bytes -ge 1GB) {
        return ('{0:N2} GB' -f ($Bytes / 1GB))
    } elseif ($Bytes -ge 1MB) {
        return ('{0:N2} MB' -f ($Bytes / 1MB))
    } elseif ($Bytes -ge 1KB) {
        return ('{0:N2} KB' -f ($Bytes / 1KB))
    } else {
        return ("$Bytes B")
    }
}

function Get-DirectorySizeBytes {
    param([string]$Path)
    if (-not (Test-Path -LiteralPath $Path)) {
        return [long]0
    }
    $item = Get-Item -LiteralPath $Path -Force -ErrorAction SilentlyContinue
    if ($null -eq $item) {
        return [long]0
    }
    if (-not $item.PSIsContainer) {
        return [long]$item.Length
    }
    $measure = Get-ChildItem -LiteralPath $Path -Recurse -Force -File -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum
    if ($null -eq $measure -or $null -eq $measure.Sum) {
        return [long]0
    }
    return [long]$measure.Sum
}

# Build verified target list and measure sizes
$repoRootPrefix = $repoRoot.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
$targetEntries = @()
[long]$totalBeforeBytes = 0

foreach ($rel in $selectedRelTargets) {
    if ($allowedTargets -notcontains $rel) {
        Write-Error "Internal safety check failed: '$rel' is not in the allowlist."
        exit 1
    }

    $fullPath = [System.IO.Path]::GetFullPath((Join-Path $repoRoot $rel))
    if (-not $fullPath.StartsWith($repoRootPrefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        Write-Error "Safety check failed: '$fullPath' is outside verified repository root '$repoRoot'."
        exit 1
    }

    $exists = Test-Path -LiteralPath $fullPath
    [long]$sizeBytes = if ($exists) { Get-DirectorySizeBytes -Path $fullPath } else { 0 }
    $totalBeforeBytes += $sizeBytes

    $targetEntries += [PSCustomObject]@{
        RelativePath = ($rel -replace '\\', '/')
        FullPath     = $fullPath
        Exists       = $exists
        SizeBytes    = $sizeBytes
    }
}

Write-Output "Echo AI Build Cleanup"
Write-Output "  Repo root : $repoRoot"
Write-Output "  Mode      : $modeName"
Write-Output "  Dry run   : $(if ($DryRun) { 'Yes' } else { 'No' })"
Write-Output ""
Write-Output "Selected targets:"

$existingEntries = @($targetEntries | Where-Object { $_.Exists })
foreach ($entry in $targetEntries) {
    if ($entry.Exists) {
        Write-Output ("  [EXISTS]  {0,-32} {1}" -f $entry.RelativePath, (Format-ByteSize $entry.SizeBytes))
    } else {
        Write-Output ("  [ABSENT]  {0,-32} 0 B" -f $entry.RelativePath)
    }
}
Write-Output ""
Write-Output ("Total size before cleanup: {0}" -f (Format-ByteSize $totalBeforeBytes))

if ($existingEntries.Count -eq 0) {
    Write-Output "Nothing to clean. All selected build artifact directories are already absent."
    exit 0
}

if ($DryRun) {
    Write-Output ""
    Write-Output "[DRY RUN] No files were deleted."
    Write-Output "Summary:"
    Write-Output ("  Before : {0}" -f (Format-ByteSize $totalBeforeBytes))
    Write-Output ("  Freed  : 0 B (would free {0})" -f (Format-ByteSize $totalBeforeBytes))
    Write-Output ("  After  : {0}" -f (Format-ByteSize $totalBeforeBytes))
    exit 0
}

if (-not $Force) {
    $reply = Read-Host "Proceed with deleting these build artifacts? [y/N]"
    if ($reply -notmatch '^(y|yes)$') {
        Write-Output "Aborted. No files were deleted."
        exit 0
    }
}

Write-Output ""
foreach ($entry in $existingEntries) {
    Write-Output "Removing $($entry.RelativePath)..."
    Remove-Item -LiteralPath $entry.FullPath -Recurse -Force
}

[long]$totalAfterBytes = 0
foreach ($entry in $existingEntries) {
    if (Test-Path -LiteralPath $entry.FullPath) {
        $totalAfterBytes += Get-DirectorySizeBytes -Path $entry.FullPath
    }
}
[long]$freedBytes = [Math]::Max([long]0, $totalBeforeBytes - $totalAfterBytes)

Write-Output ""
Write-Output "Cleanup complete. Summary:"
Write-Output ("  Before : {0}" -f (Format-ByteSize $totalBeforeBytes))
Write-Output ("  Freed  : {0}" -f (Format-ByteSize $freedBytes))
Write-Output ("  After  : {0}" -f (Format-ByteSize $totalAfterBytes))
exit 0
