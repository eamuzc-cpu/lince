# Compila Lince y su instalador y deja dist\lince-setup.exe.
# Para publicar, córrelo DESDE LA COPIA EXPORTADA (no desde tu repo): así el exe no lleva tus rutas.
# Cargo trabaja en una carpeta neutra: las dependencias con código C incrustan la ruta de su fuente, y la de siempre
# (`%USERPROFILE%\.cargo`) lleva tu nombre de usuario. La primera vez vuelve a descargar las dependencias.
param([string]$Salida = (Join-Path $PSScriptRoot '..\dist'))
$ErrorActionPreference = 'Continue'
$raiz = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$env:PATH = "$HOME\.cargo\bin;$env:PATH"
$cargoAntes = $env:CARGO_HOME
$env:CARGO_HOME = Join-Path $env:ProgramData 'lince-cargo'
# +crt-static: sin esto el .exe pide VCRUNTIME140.dll (el runtime de Visual C++), que muchos PC no tienen. RUSTFLAGS reemplaza a .cargo/config.toml.
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE=~ --remap-path-prefix=$($env:CARGO_HOME)=cargo --remap-path-prefix=$raiz=lince"

Push-Location $raiz
try {
    cargo build --release
    if ($LASTEXITCODE) { throw 'no compiló Lince' }
    $env:LINCE_EXE_PATH = Join-Path $raiz 'target\release\lince.exe'
    cargo build --release --manifest-path instalador\Cargo.toml
    if ($LASTEXITCODE) { throw 'no compiló el instalador' }
}
finally { Pop-Location; $env:RUSTFLAGS = $null; $env:LINCE_EXE_PATH = $null; $env:CARGO_HOME = $cargoAntes }

# Ningún ejecutable puede llevar rutas de tu usuario (tampoco en su forma corta de 8.3).
$perfil = Split-Path $env:USERPROFILE -Leaf
foreach ($exe in (Join-Path $raiz 'target\release\lince.exe'), (Join-Path $raiz 'instalador\target\release\lince-setup.exe')) {
    $texto = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe))
    $n = [regex]::Matches($texto, "[\\/]Users[\\/]$([regex]::Escape($perfil))[\\/]", 'IgnoreCase').Count
    if ($n) { throw "$(Split-Path $exe -Leaf) lleva tu usuario en $n rutas: no lo publiques." }
}

New-Item -ItemType Directory -Force $Salida | Out-Null
Copy-Item (Join-Path $raiz 'instalador\target\release\lince-setup.exe') (Join-Path $Salida 'lince-setup.exe') -Force -ErrorAction Stop
Write-Output "Instalador: $(Join-Path (Resolve-Path $Salida) 'lince-setup.exe')"
