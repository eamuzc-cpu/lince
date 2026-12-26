# Copia a una carpeta aparte SOLO lo permitido de un commit, la revisa y deja un repositorio git nuevo con un único commit.
# No crea nada en GitHub ni añade remotos: publicar es decisión tuya.
#
#   powershell -ExecutionPolicy Bypass -File herramientas\exportar-publico.ps1 -NombreAutor "Tu Nombre" [-Destino D:\lince-publico] [-Commit HEAD]
#
# Si queda el marcador de autor, la exportación falla (-NombreAutor lo reemplaza). El nombre publicado a propósito se declara
# en la lista privada con una línea «PERMITIDO: …» y solo vale en LICENSE, README.md y CONTRIBUTING.md.
#
# Falla (sin commit) si el escáner halla algo con forma de secreto o algún nombre de la lista privada
# (.equipo\v22-prohibidos.txt, que no se exporta), o si aparece una imagen fuera de los sitios previstos.
param(
    [string]$Destino = 'D:\lince-publico',
    [string]$Commit = 'HEAD',
    [string]$NombreAutor = '',
    [string]$Autor = 'Lince',
    [string]$Correo = 'lince@localhost'
)
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path

# LISTA BLANCA: lo que no está aquí no sale (.equipo, docs, memoria, lince.toml, capturas, claude-aislado.json…).
$permitido = @('src', 'ui', 'tests', 'movil-app', 'assets', 'agentes', 'instalador', 'servidor', 'herramientas', 'docs/media', '.cargo',
    'Cargo.toml', 'Cargo.lock', 'build.rs', 'README.md', 'CONTRIBUTING.md', 'CHANGELOG.md', 'LICENSE', 'lince.ejemplo.toml', 'claude-aislado.ejemplo.json')

$Destino = [IO.Path]::GetFullPath($Destino)
$dentro = $Destino.TrimEnd('\').ToLowerInvariant() + '\'
if ($dentro.StartsWith($repo.TrimEnd('\').ToLowerInvariant() + '\')) { throw 'El destino no puede estar dentro del repositorio.' }
if ((Test-Path $Destino) -and (Get-ChildItem $Destino -Force | Select-Object -First 1)) { throw "$Destino no está vacía: bórrala o elige otra." }
$prohibidos = Join-Path $repo '.equipo\v22-prohibidos.txt'
if (-not (Test-Path $prohibidos)) { throw "Falta la lista privada $($prohibidos): sin ella no se puede revisar." }
$lince = Join-Path $repo 'target\debug\lince.exe'
$env:PATH = "$HOME\.cargo\bin;$env:PATH"
$ErrorActionPreference = 'Continue'
Push-Location $repo
cargo build 2>$null
$compilo = $LASTEXITCODE -eq 0
$existentes = $permitido | Where-Object { (git ls-tree --name-only $Commit -- $_) }
# De docs/ solo sale media/: el resto son planes propios.
$excluidos = git ls-tree --name-only $Commit | Where-Object { $permitido -notcontains $_ -and $_ -ne 'docs' }
$tar = Join-Path $env:TEMP "lince-export-$PID.tar"
git archive --format=tar -o $tar $Commit -- $existentes
$empaquetado = $LASTEXITCODE -eq 0
Pop-Location
if (-not $compilo) { throw 'No compiló Lince (hace falta para el escáner).' }
if (-not $empaquetado) { throw 'git archive falló.' }

New-Item -ItemType Directory -Force $Destino | Out-Null
# tar de Windows, no el de Git Bash (ese toma «C:» por un servidor remoto y falla en silencio).
& (Join-Path $env:SystemRoot 'System32\tar.exe') -xf $tar -C $Destino
if ($LASTEXITCODE) { throw 'tar no pudo extraer la exportación.' }
Remove-Item $tar -Force
if (-not (Test-Path (Join-Path $Destino 'Cargo.toml')) -or -not (Test-Path (Join-Path $Destino 'src'))) { throw "La exportación en $Destino quedó sin Cargo.toml ni src: no se publica." }
$utf8 = New-Object Text.UTF8Encoding $false
[IO.File]::WriteAllText((Join-Path $Destino '.gitignore'), "/target`n/instalador/target`n/dist/`n/memoria/`n/lince.toml`n*.log`n*.gen.json`n", $utf8)

# El nombre del autor entra solo en estos tres archivos.
$conAutor = @('LICENSE', 'README.md', 'CONTRIBUTING.md')
$marcador = 'NOMBRE' + '_AUTOR' # partido para que este script no se marque a sí mismo
if ($NombreAutor) {
    foreach ($n in $conAutor) {
        $r = Join-Path $Destino $n
        if (Test-Path $r) { [IO.File]::WriteAllText($r, [IO.File]::ReadAllText($r, [Text.Encoding]::UTF8).Replace($marcador, $NombreAutor), $utf8) }
    }
}

Write-Output "Excluido: $($excluidos -join ', ')"
$fallos = 0
$pendientes = Get-ChildItem $Destino -Recurse -File -Force | Select-String -Pattern $marcador -CaseSensitive -List | ForEach-Object { $_.Path.Substring($Destino.Length + 1) }
if ($pendientes) { Write-Output "FALTA EL NOMBRE DEL AUTOR (-NombreAutor) en: $($pendientes -join ', ')"; $fallos++ }

# 1) Forma de secreto: el mismo filtro de Lince, con los valores inventados permitidos por huella.
& $lince --escanear $Destino (Join-Path $repo 'herramientas\falsos-permitidos.txt')
if ($LASTEXITCODE) { $fallos++ }

# 2) Nombres de la lista privada, en el contenido y en los nombres de archivo.
$lista = Get-Content $prohibidos -Encoding UTF8 | Where-Object { $_ -and -not $_.StartsWith('#') }
$permitidos = @($lista | Where-Object { $_ -like 'PERMITIDO: *' } | ForEach-Object { $_.Substring(11).Trim() }) + @($NombreAutor) | Where-Object { $_ }
$patrones = $lista | Where-Object { $_ -notlike 'PERMITIDO: *' }
$archivos = Get-ChildItem $Destino -Recurse -File -Force
# Librerías de terceros comparadas con su paquete original (npm): en estos archivos exactos, las siglas de 2 o 3 letras son
# variables minificadas. Los nombres largos sí se buscan, y si el archivo cambia vuelve a revisarse entero.
$originales = @(
    '9A3CB00F264592A44C0E67C10198826F4A58B585D99E9469F40184E19820410C' # ui\vendor\monaco\vs\assets\ts.worker-UVPVlqGu.js
    '790537262FC78A764E121E6B92B959BCD3F5C310B47D9D9B9E92E17FE0AF5336' # ui\vendor\monaco\ThirdPartyNotices.txt
    'BC34AECDB29D5F51297784776A071DC9627C63B91F9E421D0C50D601F038227A' # ui\vendor\monaco\vs\editor-CG9c2pE-.js
    '08FD9C9E3AE64576DAD42660A76563CBE34F4981690883048E5CA8F2ECC3E17B' # ui\vendor\monaco\vs\toggleHighContrast-CmI6H2gJ.js
    'AEE635CD86FD718AF224D460E786422A76EEAE4C59719EB89F6925F9514D39E1' # ui\vendor\ruff\ruff_wasm_bg.wasm
)
$verificados = @($archivos | Where-Object { $_.FullName -like '*\ui\vendor\*' -and $originales -contains (Get-FileHash $_.FullName).Hash } | ForEach-Object { $_.FullName })
$nombres = 0
foreach ($p in $patrones) {
    $sensible = $p.StartsWith('(?-i)')
    $rx = $p -replace '^\(\?-i\)', ''
    foreach ($f in $archivos) {
        if ($f.Extension -in '.png', '.ico', '.woff2', '.jar', '.webp', '.gif', '.mp4', '.pdf') { continue }
        $relativo = $f.FullName.Substring($Destino.Length + 1)
        if ($verificados -contains $f.FullName -and $rx.Replace('\b', '').Length -lt 5) { continue }
        foreach ($h in (Select-String -LiteralPath $f.FullName -Pattern $rx -CaseSensitive:$sensible -Encoding UTF8)) {
            # Tu nombre, puesto a propósito en la licencia y los créditos, no cuenta.
            $linea = $h.Line
            if ($conAutor -contains $relativo) { foreach ($ok in $permitidos) { $linea = $linea.Replace($ok, '') } }
            if (($sensible -and $linea -cnotmatch $rx) -or (-not $sensible -and $linea -notmatch $rx)) { continue }
            Write-Output "NOMBRE PROHIBIDO ($p): $($relativo):$($h.LineNumber)"; $nombres++
        }
        if (($sensible -and $relativo -cmatch $rx) -or (-not $sensible -and $relativo -match $rx)) { Write-Output "NOMBRE PROHIBIDO ($p) en la ruta: $relativo"; $nombres++ }
    }
}
Write-Output "nombres prohibidos: $nombres hallazgos en $($archivos.Count) archivos"
if ($nombres) { $fallos++ }

# 3) Imágenes: el escáner no las lee, así que solo se admiten en los sitios previstos (iconos y capturas genéricas).
$medios = $archivos | Where-Object { $_.Extension -in '.png', '.jpg', '.jpeg', '.webp', '.gif', '.mp4', '.pdf' }
$sueltas = $medios | ForEach-Object { $_.FullName.Substring($Destino.Length + 1) } | Where-Object { $_ -notmatch '^(assets|docs\\media|movil-app\\android\\app\\src\\main\\res)\\' }
if ($sueltas) { Write-Output "IMÁGENES O VIDEOS FUERA DE LUGAR: $($sueltas -join ', ')"; $fallos++ }

# 4) Metadatos: se mira dentro de cada imagen y video. Los patrones cortos saldrían solos en bytes al azar.
$largos = @($patrones | Where-Object { -not $_.StartsWith('(?-i)') -and $_.Replace('\b', '').Length -ge 5 }) + @('[\\/]Users[\\/]')
$enBinarios = 0
foreach ($f in $medios) {
    $crudo = [IO.File]::ReadAllBytes($f.FullName)
    # Dos lecturas: byte a byte y como UTF-8 (los nombres con tilde solo coinciden en esta).
    $bytes = [Text.Encoding]::GetEncoding(28591).GetString($crudo)
    $utf = [Text.Encoding]::UTF8.GetString($crudo)
    foreach ($p in $largos) {
        if ($bytes -match $p -or $utf -match $p) { Write-Output "METADATOS ($p): $($f.FullName.Substring($Destino.Length + 1))"; $enBinarios++ }
    }
}
Write-Output "metadatos en $($medios.Count) imágenes y videos: $enBinarios hallazgos"
if ($enBinarios) { $fallos++ }

# 5) Enlaces rotos del README: cada ruta relativa tiene que existir en la exportación.
$readme = Join-Path $Destino 'README.md'
$rotos = @()
if (Test-Path $readme) {
    $texto = [IO.File]::ReadAllText($readme, [Text.Encoding]::UTF8)
    $rutas = [regex]::Matches($texto, '(?:src|href)="([^"#]+)"|\]\(([^)#\s]+)\)') | ForEach-Object { if ($_.Groups[1].Success) { $_.Groups[1].Value } else { $_.Groups[2].Value } }
    $rotos = @($rutas | Where-Object { $_ -notmatch '^[a-z]+:' } | Sort-Object -Unique | Where-Object { -not (Test-Path (Join-Path $Destino $_)) })
}
if ($rotos) { Write-Output "ENLACES ROTOS EN EL README: $($rotos -join ', ')"; $fallos++ }

if ($fallos) { throw "La exportación NO está limpia: no se creó el repositorio. Revisa y borra $Destino." }

$ErrorActionPreference = 'Continue'
Push-Location $Destino
git init -q -b main
git config core.autocrlf false
git add -A
git -c "user.name=$Autor" -c "user.email=$Correo" commit -q -m 'Lince: primera versión pública'
git log --format='commit único de: %an <%ae>'
$remotos = git remote
Pop-Location
Write-Output "Listo en $Destino (sin remotos: '$remotos'). No se ha publicado nada."
