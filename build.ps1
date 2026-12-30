$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (!$args.Count) { $args = @('build', '--release') }
    cargo @args
    if ($LASTEXITCODE -ne 0) { throw "Cargo exited with code $LASTEXITCODE" }
} finally {
    Pop-Location
}
