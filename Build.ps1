# Run in a PowerShell process. Uses only the installed MSVC toolchain and local Cargo cache.
[CmdletBinding()]
param([switch]$FetchSources)
$ErrorActionPreference = 'Stop'
$revision = '06565be972cd716f13ef58b1660ff55b650cec54'
$source = Join-Path $PSScriptRoot 'third_party\rune'
$process = [System.Diagnostics.Process]::GetCurrentProcess()
$original = $process.PriorityClass
Push-Location $PSScriptRoot
try {
    $process.PriorityClass = 'BelowNormal'
    if ($FetchSources -and !(Test-Path -LiteralPath $source)) {
        git init --quiet $source
        if ($LASTEXITCODE) {throw 'Cannot initialize the dependency directory'}
        git -C $source fetch --depth 1 https://github.com/anomalyco/rune $revision
        if ($LASTEXITCODE) {throw 'Cannot fetch the pinned Rune revision'}
        git -C $source checkout --quiet --detach $revision
        if ($LASTEXITCODE) {throw 'Cannot check out the pinned Rune revision'}
    }
    if (!(Test-Path -LiteralPath "$source\.git") -or (git -C $source rev-parse HEAD) -ne $revision) {
        throw "Expected Rune $revision at $source. Use -FetchSources for a fresh checkout."
    }
    $options = @('--locked','--release','-j','3')
    if (!$FetchSources) { $options += '--offline' }
    cargo +1.98.1 build @options
    if ($LASTEXITCODE) {throw 'Release build failed'}
    cargo +1.98.1 test @options
    if ($LASTEXITCODE) {throw 'Release tests failed'}
} finally {
    $process.PriorityClass = $original
    Pop-Location
}
