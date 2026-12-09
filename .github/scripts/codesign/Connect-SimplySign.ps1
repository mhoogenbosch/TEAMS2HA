# Installs SimplySign Desktop on the disposable Windows runner, signs in with a TOTP computed from the
# otpauth:// URI and waits until the Certum code-signing certificate is usable from CurrentUser\My.
# Afterwards the job has CODESIGN_THUMBPRINT, CODESIGN_SIGNTOOL and CODESIGN_SIMPLYSIGN_EXE in its env,
# which Sign-File.ps1 (Tauri's bundle.windows.signCommand) uses.
#
# Secrets come from the environment only (the job runs in the "codesign" environment):
#   CODESIGN_EMAIL               SimplySign account e-mail            (secret CERTUM_EMAIL)
#   CODESIGN_OTPAUTH             otpauth://totp/... of the QR code   (secret CERTUM_OTPAUTH)
#   CODESIGN_THUMBPRINT_EXPECTED SHA-1 thumbprint to pin (optional)   (variable CERTUM_THUMBPRINT)
# Nothing secret is printed: the TOTP secret and every code are masked. The certificate subject (a
# person's name) is not printed either: the logs of a public repository are public.
#
# Approach after TIANLI0/codesign (MIT), rewritten for this repository.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'Totp.ps1')

# --- 1. Install the pinned SimplySign Desktop build ----------------------------------------------
# Pinned by SHA-256 (checked against the download on 09-12-2026) and by its Authenticode publisher.
# Updating: pick the version from https://files.certum.eu/software/SimplySignDesktop/Windows/ and
# replace both values.
$version = '9.4.5.95'
$sha256 = '6309E8B46F1F4E786288E777AEF515A2C30D885165B71A21191E9941BADEBD6B'
$url = "https://files.certum.eu/software/SimplySignDesktop/Windows/$version/SimplySignDesktop-$version-64-bit-en.msi"
$exe = Join-Path $env:ProgramFiles 'Certum\SimplySign Desktop\SimplySignDesktop.exe'

if (-not (Test-Path -LiteralPath $exe)) {
    $msi = Join-Path $env:RUNNER_TEMP "SimplySignDesktop-$version.msi"
    for ($i = 1; ; $i++) {
        try { Invoke-WebRequest -Uri $url -OutFile $msi -TimeoutSec 180 -UseBasicParsing; break }
        catch { if ($i -ge 3) { throw }; Write-Host "Download attempt $i failed: $($_.Exception.Message)"; Start-Sleep -Seconds (5 * $i) }
    }
    $actual = (Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash
    if ($actual -ne $sha256) { throw "SimplySign installer hash $actual does not match the pinned $version build." }
    $sig = Get-AuthenticodeSignature -LiteralPath $msi
    if ($sig.Status -ne 'Valid' -or $sig.SignerCertificate.Subject -notmatch 'Asseco|Certum') {
        throw "SimplySign installer is not validly signed by Asseco/Certum ($($sig.Status))."
    }
    $p = Start-Process msiexec.exe -ArgumentList @('/i', "`"$msi`"", '/quiet', '/norestart', 'ALLUSERS=1', 'REBOOT=ReallySuppress') -PassThru -Wait
    if ($p.ExitCode -notin 0, 3010) { throw "SimplySign installation failed (msiexec exit code $($p.ExitCode))." }
}
if (-not (Test-Path -LiteralPath $exe)) { throw "SimplySign Desktop is missing after installation: $exe" }

# Unattended settings (no credentials): no login dialog when signtool asks for the key, so a dropped
# session fails fast instead of hanging the job; certificates stay registered while connected.
$reg = 'HKCU:\Software\Certum\SimplySign'
New-Item -Path $reg -Force | Out-Null
$settings = [ordered]@{
    ShowLoginDialogOnStart = 0; ShowLoginDialogOnAppRequest = 0; RememberLastUserName = 0; Autostart = 0
    UnregisterCertificatesOnDisconnect = 1; RememberPINinCSP = 1; ForgetPINinCSPonDisconnect = 1; LangID = 9
}
foreach ($name in $settings.Keys) { New-ItemProperty -Path $reg -Name $name -Value $settings[$name] -PropertyType DWord -Force | Out-Null }

$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" -ErrorAction SilentlyContinue |
    Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
if (-not $signtool) { throw 'signtool.exe (Windows SDK) not found on this runner.' }

# --- 2. Sign in -------------------------------------------------------------------------------------
$trim = [char[]]@([char]0xFEFF, ' ', "`t", "`r", "`n", '"', "'")
$email = "$env:CODESIGN_EMAIL".Trim($trim)
$otpUri = "$env:CODESIGN_OTPAUTH".Trim($trim)
$expected = ("$env:CODESIGN_THUMBPRINT_EXPECTED" -replace '[^0-9A-Fa-f]', '').ToUpperInvariant()
if (-not $email -or -not $otpUri) {
    throw 'CERTUM_EMAIL / CERTUM_OTPAUTH are empty: set them as secrets of the "codesign" environment (docs/CODESIGNING.md).'
}
if ($expected -and $expected.Length -ne 40) { throw 'CERTUM_THUMBPRINT must be 40 hexadecimal characters (SHA-1).' }
$otp = ConvertFrom-OtpAuthUri $otpUri
Write-Host "::add-mask::$($otp.Secret)"
$key = ConvertFrom-Base32 $otp.Secret

# A fresh code early in its window, from a period after the previous attempt: Certum refuses a second
# try with a code of a period that was already used.
$script:lastPeriod = -1L
function Get-FreshCode {
    while ($true) {
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
        $period = [long][Math]::Floor($now / $otp.Period)
        $left = $otp.Period - ($now % $otp.Period)
        if ($period -gt $script:lastPeriod -and $left -ge 20) { break }
        Start-Sleep -Seconds ($left + 1)
    }
    $script:lastPeriod = $period
    $code = Get-TotpCode -Key $key -Counter $period -Algorithm $otp.Algorithm -Digits $otp.Digits
    Write-Host "::add-mask::$code"
    $code
}

function Find-SigningCertificate {
    $all = @(Get-ChildItem Cert:\CurrentUser\My -ErrorAction SilentlyContinue | Where-Object {
        $_.HasPrivateKey -and ($_.EnhancedKeyUsageList | Where-Object { $_.ObjectId -eq '1.3.6.1.5.5.7.3.3' }) -and
        $_.NotBefore -le (Get-Date) -and $_.NotAfter -gt (Get-Date)
    })
    if ($expected) { return @($all | Where-Object { $_.Thumbprint -eq $expected }) | Select-Object -First 1 }
    $certum = @($all | Where-Object { $_.Issuer -match 'Certum' })
    if ($certum.Count -gt 1) { throw "Several Certum code-signing certificates are available; set CERTUM_THUMBPRINT." }
    $certum | Select-Object -First 1
}

function Wait-Certificate([int]$Seconds) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    do {
        $c = Find-SigningCertificate
        if ($c) { return $c }
        Start-Sleep -Seconds 2
    } while ((Get-Date) -lt $deadline)
    $null
}

$cert = $null
# a) The client's own unattended login: SimplySignDesktop.exe /autologin <account> <code>.
for ($attempt = 1; $attempt -le 3 -and -not $cert; $attempt++) {
    $code = Get-FreshCode
    Write-Host "Login attempt $attempt (/autologin)..."
    Start-Process -FilePath $exe -ArgumentList @('/autologin', $email, $code) | Out-Null
    $cert = Wait-Certificate 45
}

# b) Fallback: type account, Tab, code, Enter into the login dialog via the clipboard.
if (-not $cert) {
    Write-Host 'Falling back to the login dialog...'
    Get-Process SimplySignDesktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 3
    New-ItemProperty -Path $reg -Name ShowLoginDialogOnStart -Value 1 -PropertyType DWord -Force | Out-Null
    $shell = New-Object -ComObject WScript.Shell
    for ($attempt = 1; $attempt -le 2 -and -not $cert; $attempt++) {
        if (-not (Get-Process SimplySignDesktop -ErrorAction SilentlyContinue)) { Start-Process -FilePath $exe | Out-Null }
        Start-Sleep -Seconds 10
        $proc = Get-Process SimplySignDesktop -ErrorAction SilentlyContinue | Select-Object -First 1
        if (-not $proc -or -not $shell.AppActivate($proc.Id)) { continue }
        $code = Get-FreshCode
        Start-Sleep -Milliseconds 500
        Set-Clipboard -Value $email; $shell.SendKeys('^a'); $shell.SendKeys('{DEL}'); $shell.SendKeys('^v'); Start-Sleep -Milliseconds 300
        $shell.SendKeys('{TAB}'); Start-Sleep -Milliseconds 300
        Set-Clipboard -Value $code; $shell.SendKeys('^a'); $shell.SendKeys('{DEL}'); $shell.SendKeys('^v'); Start-Sleep -Milliseconds 300
        $shell.SendKeys('{ENTER}')
        Set-Clipboard -Value ' '
        $cert = Wait-Certificate 45
    }
}

if (-not $cert) {
    throw 'SimplySign login failed: no Certum code-signing certificate appeared in CurrentUser\My. Check the CERTUM_EMAIL / CERTUM_OTPAUTH secrets and that the certificate is active.'
}

Write-Host "Connected. Issuer: $($cert.Issuer)"
Write-Host "  thumbprint: $($cert.Thumbprint)"
Write-Host "  valid to:   $($cert.NotAfter.ToString('yyyy-MM-dd'))"
if ($cert.NotAfter -lt (Get-Date).AddDays(30)) {
    Write-Host "::warning::The code-signing certificate expires on $($cert.NotAfter.ToString('yyyy-MM-dd')). Renew it at Certum."
}
if (-not $expected) { Write-Host "::notice::Pin this certificate: set CERTUM_THUMBPRINT=$($cert.Thumbprint) in the codesign environment." }

@(
    "CODESIGN_THUMBPRINT=$($cert.Thumbprint)"
    "CODESIGN_SIGNTOOL=$($signtool.FullName)"
    "CODESIGN_SIMPLYSIGN_EXE=$exe"
) | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
