[CmdletBinding()]
param(
    [string]$MsiPath,
    [Parameter(Mandatory)][string]$NsisPath,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][string]$Commit,
    [Parameter(Mandatory)][string]$RunId,
    [Parameter(Mandatory)][string]$RunAttempt,
    [Parameter(Mandatory)][string]$Ref,
    [string[]]$LogPaths = @()
)

$ErrorActionPreference = 'Stop'

foreach ($path in @($MsiPath, $NsisPath)) {
    if (-not $path) { continue }
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "Candidate installer is missing: $path"
    }
}

if ($MsiPath -and [System.IO.Path]::GetExtension($MsiPath) -ne '.msi') {
    throw 'MSI candidate path must end in .msi'
}
if ([System.IO.Path]::GetExtension($NsisPath) -ne '.exe') {
    throw 'NSIS candidate path must end in .exe'
}

$output = [System.IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $output) {
    if (@(Get-ChildItem -LiteralPath $output -Force).Count -gt 0) {
        throw "Candidate output directory must be empty: $output"
    }
} else {
    New-Item -ItemType Directory -Path $output -Force | Out-Null
}

if ($MsiPath) {
    Copy-Item -LiteralPath $MsiPath -Destination $output
}
Copy-Item -LiteralPath $NsisPath -Destination $output
foreach ($logPath in $LogPaths) {
    if (-not (Test-Path -LiteralPath $logPath -PathType Leaf)) {
        throw "Candidate validation log is missing: $logPath"
    }
    Copy-Item -LiteralPath $logPath -Destination $output
}

$files = @(Get-ChildItem -LiteralPath $output -File | Sort-Object Name)
$artifacts = @(
    foreach ($file in $files) {
        [ordered]@{
            name = $file.Name
            size_bytes = $file.Length
            sha256 = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        }
    }
)

$metadata = [ordered]@{
    state = 'validated-non-publishing-candidate'
    version = $Version
    commit = $Commit
    workflow_run_id = $RunId
    workflow_run_attempt = $RunAttempt
    ref = $Ref
    validation = if ($MsiPath) { 'MSI and NSIS install/uninstall passed' } else { 'NSIS install/uninstall passed' }
    artifacts = $artifacts
}
$encoding = [System.Text.UTF8Encoding]::new($false)
[System.IO.File]::WriteAllText(
    (Join-Path $output 'candidate.json'),
    ($metadata | ConvertTo-Json -Depth 5) + "`n",
    $encoding
)

$manifest = @(
    Get-ChildItem -LiteralPath $output -File |
        Sort-Object Name |
        ForEach-Object {
            $hash = (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            "$hash  $($_.Name)"
        }
)
[System.IO.File]::WriteAllLines((Join-Path $output 'SHA256SUMS.txt'), $manifest, $encoding)
