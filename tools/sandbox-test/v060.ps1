# Regression checks for the local build. No browser or desktop interaction is needed.
function Checks060($exe) {
    $vi = (Get-Item -LiteralPath $exe).VersionInfo
    Check 'local build: executable description' ($vi.FileDescription -eq 'Rustshot (local build)') $vi.FileDescription
    $help = & $exe --help | Out-String
    Check 'local build: help lists settings' ($LASTEXITCODE -eq 0 -and $help -match '(?m)^\s*settings\s') ''
    Check 'local build: no uploader or updater command' ($help -notmatch '--upload|(?m)^\s*update\s') ''
}
