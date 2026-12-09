# Authenticode-signs one file with the Certum certificate that Connect-SimplySign.ps1 made available.
# Tauri calls this for every binary it produces (the app exe, the NSIS installer and its uninstaller)
# through bundle.windows.signCommand, before it computes the updater signatures (.sig), so those stay
# valid. Fails the build when a file cannot be signed: an unsigned release must not go out silently.
param([Parameter(Mandatory)][string]$Path)
$ErrorActionPreference = 'Stop'

$signtool = $env:CODESIGN_SIGNTOOL
$thumbprint = $env:CODESIGN_THUMBPRINT
if (-not $signtool -or -not $thumbprint) { throw 'CODESIGN_SIGNTOOL / CODESIGN_THUMBPRINT not set: Connect-SimplySign.ps1 did not run.' }

# The timestamp keeps the signature valid after the certificate expires. Timestamp servers have
# hiccups, so retry before giving up.
for ($i = 1; ; $i++) {
    & $signtool sign /sha1 $thumbprint /fd sha256 /tr 'http://time.certum.pl' /td sha256 /d 'Teams2HA' $Path
    if ($LASTEXITCODE -eq 0) { break }
    if ($i -ge 3) { throw "signtool sign failed for $Path (exit code $LASTEXITCODE)." }
    Write-Host "Signing attempt $i failed; retrying..."
    Start-Sleep -Seconds (10 * $i)
}
& $signtool verify /pa $Path
if ($LASTEXITCODE -ne 0) { throw "signtool verify failed for $Path." }
