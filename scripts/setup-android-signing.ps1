# Uploads the Android signing key to this repo's GitHub Actions secrets.
# Uses -Keystore if it exists, otherwise creates a new key there (keytool asks for a password).
# Keep a backup of the keystore and password: updates must be signed with the same key.
param([string]$Keystore = "$HOME\watchlist-release.keystore")
$ErrorActionPreference = 'Stop'

if (-not (Test-Path $Keystore)) {
    Write-Host "Creating a new key at $Keystore"
    keytool -genkeypair -keystore $Keystore -storetype PKCS12 -alias watchlist `
        -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=Watchlist"
    if ($LASTEXITCODE -ne 0) { throw 'keytool could not create the key.' }
}

$secure = Read-Host "Password of $Keystore" -AsSecureString
$env:KSPASS = [Runtime.InteropServices.Marshal]::PtrToStringAuto(
    [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
try {
    $listing = keytool -list -v -keystore $Keystore -storepass:env KSPASS
    if ($LASTEXITCODE -ne 0) { throw 'Wrong password or unreadable keystore.' }
    $alias = ($listing | Select-String '^Alias name: (.+)$' | Select-Object -First 1).Matches[0].Groups[1].Value

    [Convert]::ToBase64String([IO.File]::ReadAllBytes((Resolve-Path $Keystore))) |
        gh secret set ANDROID_KEYSTORE_BASE64
    if ($LASTEXITCODE -ne 0) { throw 'gh could not set the secret.' }
    $env:KSPASS | gh secret set ANDROID_KEYSTORE_PASSWORD
    if ($LASTEXITCODE -ne 0) { throw 'gh could not set the secret.' }
    $alias | gh secret set ANDROID_KEY_ALIAS
    if ($LASTEXITCODE -ne 0) { throw 'gh could not set the secret.' }
    Write-Host 'Signing secrets uploaded.'
}
finally {
    Remove-Item Env:KSPASS
}
