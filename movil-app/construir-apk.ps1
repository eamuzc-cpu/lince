# Compila el APK de depuración y lo deja en movil-app\dist\lince-movil.apk.
# Requiere: Node, Android Studio (su JDK) y el SDK con las licencias ya aceptadas por ti en SDK Manager.
# Este script no acepta licencias ni descarga componentes del SDK (android.builder.sdkDownload=false).
#
# App Links (el QR abre la app): el APK trae el nombre *.ts.net de TU PC en el manifiesto (-Dns, o se lee de Lince si está
# abierto en el puerto 7878) y la huella SHA-256 del certificado con que se firma se deja en dist\huella.txt: Lince la sirve en
# /.well-known/assetlinks.json (arranca Lince desde la carpeta orquestador\ para que la encuentre).
param([string]$Dns = '', [int]$Puerto = 7878, [string]$Servidor = '') # -Servidor x.ts.net: la app se conecta siempre a ese Lince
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

# Si existe este archivo, el APK se compila y firma con la clave de release; si no, se sigue con la clave debug.
$keystoreProps = Join-Path $env:USERPROFILE '.lince-movil\keystore.properties'
$firmaRelease = Test-Path $keystoreProps

if (-not $firmaRelease) {
    @(
        "AVISO: no existe $keystoreProps; se usa la clave DEBUG de Android (solo para pruebas).",
        '  Para firmar con tu propia clave, crea el keystore UNA vez (ejemplo; este script NO lo ejecuta):',
        "    keytool -genkeypair -v -keystore `"$env:USERPROFILE\.lince-movil\lince-release.jks`" -alias lince -keyalg RSA -keysize 2048 -validity 10000",
        "  y escribe $keystoreProps con: storeFile, storePassword, keyAlias, keyPassword.",
        '  Ojo: cambiar de firma obliga a desinstalar la APK anterior del teléfono, y dist\huella.txt debe salir de la clave',
        '  que firma el APK (con la clave debug sale de %USERPROFILE%\.android\debug.keystore).'
    ) | ForEach-Object { Write-Host $_ -ForegroundColor Yellow }
}

Push-Location android
try {
    if ($Servidor -and $Servidor -notmatch '^[a-z0-9.-]+\.ts\.net$') { throw "Nombre de servidor no válido: $Servidor" }
$props = @(); if ($Dns) { $props += "-PdnsPc=$Dns" }; if ($Servidor) { $props += "-Pservidor=$Servidor" }
    if ($firmaRelease) {
        & .\gradlew.bat :app:assembleRelease --console=plain @props
    } else {
        & .\gradlew.bat :app:testDebugUnitTest :app:assembleDebug --console=plain @props
    }
    if ($LASTEXITCODE) { throw 'Gradle fallo' }
}
finally { Pop-Location }

New-Item -ItemType Directory -Force dist | Out-Null

if ($firmaRelease) {
    Copy-Item android\app\build\outputs\apk\release\app-release.apk dist\lince-movil.apk -Force -ErrorAction Stop

    # Huella de la clave que firmó: se lee del propio APK con apksigner (no hace falta la contraseña).
    $huella = $null
    $apksigner = Get-ChildItem "$env:ANDROID_HOME\build-tools" -Directory -ErrorAction SilentlyContinue |
        Sort-Object Name -Descending |
        ForEach-Object { Join-Path $_.FullName 'apksigner.bat' } |
        Where-Object { Test-Path $_ } | Select-Object -First 1
    if ($apksigner) {
        $salida = (& $apksigner verify --print-certs dist\lince-movil.apk 2>$null) -join "`n"
        $m = [regex]::Match($salida, 'SHA-256 digest:\s*([0-9a-fA-F:]+)')
        if ($m.Success) {
            $huella = [regex]::Replace($m.Groups[1].Value.Replace(':', '').ToUpperInvariant(), '(.{2})(?=.)', '$1:')
        }
    }
    if ($huella) {
        Set-Content -Path dist\huella.txt -Value $huella -Encoding ascii
        Write-Output "Huella (clave release): $huella"
    } else {
        if (Test-Path dist\huella.txt) { Remove-Item dist\huella.txt -Force }
        Write-Warning 'No pude leer la huella del APK release; genera dist\huella.txt desde la clave usada: apksigner verify --print-certs dist\lince-movil.apk'
    }
} else {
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
    }
}

Write-Output "APK: $PSScriptRoot\dist\lince-movil.apk (PC en el manifiesto: $(if ($Dns) { $Dns } else { 'ninguno' }), firma: $(if ($firmaRelease) { 'release' } else { 'debug' }))"
