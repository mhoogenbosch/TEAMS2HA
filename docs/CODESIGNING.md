# Authenticode code signing

Releases can be Authenticode-signed with a Certum *Open Source Code Signing in the Cloud* certificate
(SimplySign). Signing happens in `release.yml` during the Tauri build, so the app (`teams2ha.exe`), the
NSIS installer and its uninstaller are all signed, and the updater signatures (`.sig`, `latest.json`)
are computed over the signed files.

Signing is **off** until the repository variable `CODESIGN` is set to `certum`. Without it the build is
unsigned, exactly as before.

## How it works

1. The `release` job runs in the `codesign` environment. That environment only admits `v*` tags, so
   its secrets never reach a branch or a pull request.
2. `Sign in for Authenticode signing` runs `.github/scripts/codesign/Connect-SimplySign.ps1`:
   - installs a pinned SimplySign Desktop build, checked by SHA-256 and Authenticode publisher;
   - computes the TOTP from the stored `otpauth://` URI (`Totp.ps1`: SHA256, 6 digits, 30 s);
   - signs in with `SimplySignDesktop.exe /autologin`, and falls back to typing into the login dialog;
   - waits until the certificate shows up in `CurrentUser\My`.
3. It writes a Tauri config overlay with `bundle.windows.signCommand` pointing at `Sign-File.ps1`,
   which runs `signtool sign /fd sha256 /tr http://time.certum.pl /td sha256` and `signtool verify /pa`.
4. After the build, `Check the Authenticode signatures` fails the job if the app or installer is not
   validly signed.

The two matrix builds run one after the other (`max-parallel: 1`), so they never reuse a TOTP code,
which Certum refuses.

## Setting it up (once the certificate is active)

1. **Keep the TOTP seed.** When SimplySign is activated, Certum shows a QR code for the mobile app.
   Save the full `otpauth://totp/...` URI behind it before scanning; it cannot be shown again without
   re-provisioning.
2. In *Settings → Environments → codesign*, add the secrets:
   - `CERTUM_EMAIL`: the SimplySign account e-mail;
   - `CERTUM_OTPAUTH`: the full `otpauth://totp/...` URI.
3. In *Settings → Secrets and variables → Actions → Variables* (repository), set `CODESIGN` = `certum`.
4. Release (or re-run `release.yml` on a tag). The log of the sign-in step prints the certificate
   thumbprint; pin it as the **environment** variable `CERTUM_THUMBPRINT` in `codesign`.

## Security

- The `otpauth` secret is a master credential: with it and the e-mail, anyone can sign as the
  certificate holder. It lives only in the `codesign` environment, which only `v*` tags can use.
- The workflow logs of this public repository are public: the scripts mask the seed and every code,
  and do not print the certificate subject.
- If the seed may have leaked: remove `CODESIGN`, re-provision SimplySign at Certum and replace the secret.

## Maintenance

- **Certificate renewal:** at most 459 days. The sign-in step warns 30 days ahead. After renewal,
  update `CERTUM_THUMBPRINT`.
- **SimplySign Desktop update:** take the version from
  <https://files.certum.eu/software/SimplySignDesktop/Windows/>, then update `$version` and `$sha256`
  in `Connect-SimplySign.ps1`.

The approach (TOTP plus `/autologin` on a GitHub runner) follows
[TIANLI0/codesign](https://github.com/TIANLI0/codesign) (MIT). The scripts here are a rewrite, so no
third-party action handles the secret.
