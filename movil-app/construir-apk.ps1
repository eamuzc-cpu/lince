# Compila el APK de depuración y lo deja en movil-app\dist\lince-movil.apk.
# Requiere: Node, Android Studio (su JDK) y el SDK con las licencias ya aceptadas por ti en SDK Manager.
# Este script no acepta licencias ni descarga componentes del SDK (android.builder.sdkDownload=false).
#
# App Links (el QR abre la app): el APK trae el nombre *.ts.net de TU PC en el manifiesto (-Dns, o se lee de Lince si está
# abierto en el puerto 7878) y la huella SHA-256 del certificado con que se firma se deja en dist\huella.txt: Lince la sirve en
# /.well-known/assetlinks.json (arranca Lince desde la carpeta orquestador\ para que la encuentre).
param([string]$Dns = '', [int]$Puerto = 7878)
Set-Location $PSScriptRoot
# Sin ErrorActionPreference=Stop: las notas de javac en stderr no son fallos; se mira el código de salida.

if (-not $env:JAVA_HOME) { $env:JAVA_HOME = "$env:ProgramFiles\Android\Android Studio\jbr" }
if (-not $env:ANDROID_HOME) { $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk" }
if (-not (Test-Path "$env:JAVA_HOME\bin\java.exe")) { throw "No encuentro Java en $env:JAVA_HOME (instala Android Studio)." }
if (-not (Test-Path "$env:ANDROID_HOME\platforms")) { throw "No hay SDK en ${env:ANDROID_HOME}: instalalo con Android Studio > SDK Manager." }

if (-not $Dns) {
    try { $Dns = (Invoke-RestMethod "http://127.0.0.1:$Puerto/api/movil/estado" -TimeoutSec 3).tailscale.dns } catch { $Dns = '' }
}
if ($Dns -and $Dns -notmatch '^[a-z0-9.-]+\.ts\.net$') { throw "Nombre de PC no válido: $Dns" }
if (-not $Dns) { Write-Warning 'Sin nombre de PC (-Dns): los enlaces del QR no se verificarán para la app; funcionan el escáner de la app y «Abrir en la app Lince».' }

if (-not (Test-Path node_modules)) { npm ci; if ($LASTEXITCODE) { throw 'npm ci fallo' } }
npx cap sync android
if ($LASTEXITCODE) { throw 'cap sync fallo' }

Push-Location android
try {
    $props = @(); if ($Dns) { $props += "-PdnsPc=$Dns" }
    & .\gradlew.bat :app:testDebugUnitTest :app:assembleDebug --console=plain @props
    if ($LASTEXITCODE) { throw 'Gradle fallo' }
}
finally { Pop-Location }

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item android\app\build\outputs\apk\debug\app-debug.apk dist\lince-movil.apk -Force -ErrorAction Stop

# Huella del certificado de depuración (el que firma el APK): pública, sin secretos. Se exporta el certificado y se calcula
# el SHA-256 con .NET (la salida de `keytool -list -v` falla con algunos idiomas de Windows).
$keytool = "$env:JAVA_HOME\bin\keytool.exe"
$almacen = Join-Path $env:USERPROFILE '.android\debug.keystore'
if (Test-Path $almacen) {
    $cer = Join-Path $env:TEMP "lince-debug-$PID.cer"
    & $keytool -exportcert -keystore $almacen -alias androiddebugkey -storepass android -file $cer 2>$null | Out-Null
    if (Test-Path $cer) {
        $huella = ([Security.Cryptography.SHA256]::Create().ComputeHash([IO.File]::ReadAllBytes($cer)) | ForEach-Object { $_.ToString('X2') }) -join ':'
        Remove-Item $cer -Force
        Set-Content -Path dist\huella.txt -Value $huella -Encoding ascii
        Write-Output "Huella: $huella"
    }
}Write-Output "APK: $PSScriptRoot\dist\lince-movil.apk (PC en el manifiesto: $(if ($Dns) { $Dns } else { 'ninguno' }))"
