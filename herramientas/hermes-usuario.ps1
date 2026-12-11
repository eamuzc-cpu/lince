# Crea el usuario aislado de Windows para Hermes (plan v3, Oleada 1).
# Correr UNA vez en PowerShell como ADMINISTRADOR. La contraseña la escribes tú; el script no la guarda.
#   powershell -ExecutionPolicy Bypass -File <carpeta de Lince>\herramientas\hermes-usuario.ps1
#requires -RunAsAdministrator
$ErrorActionPreference = 'Stop'
$usuario = 'lince-hermes'
$trabajo = 'C:\HermesTrabajo'          # la única carpeta donde Hermes puede escribir
$dueno = $env:USERNAME  # quien lo ejecuta: tu usuario normal, con permisos de administrador
# Tu perfil ya solo lo abren SYSTEM, Administradores y tú; estas negaciones son la segunda capa.
# El perfil entero NO va aquí: tocar su permiso hace que Windows recorra cada archivo del perfil (horas). Solo carpetas chicas.
$prohibidas = @("C:\Users\$dueno\.ssh", "C:\Users\$dueno\AppData\Local\Lince", "C:\Users\$dueno\Lince")

# 1. Usuario estándar (no administrador), sin poder cambiar su contraseña ni caducar.
if (-not (Get-LocalUser -Name $usuario -ErrorAction SilentlyContinue)) {
  $clave = Read-Host "Contraseña nueva para $usuario (guárdala en tu gestor)" -AsSecureString
  New-LocalUser -Name $usuario -Password $clave -FullName 'Lince Hermes' -Description 'Hermes aislado (Lince)' -PasswordNeverExpires -UserMayNotChangePassword | Out-Null
  Write-Host "Usuario $usuario creado."
} else { Write-Host "El usuario $usuario ya existía." }
# Grupo Usuarios (S-1-5-32-545); New-LocalUser a veces ya lo deja dentro, y eso no es error.
try { Add-LocalGroupMember -SID 'S-1-5-32-545' -Member $usuario -ErrorAction Stop } catch [Microsoft.PowerShell.Commands.MemberExistsException] { }
if (Get-LocalGroupMember -SID 'S-1-5-32-544' -Member $usuario -ErrorAction SilentlyContinue) { throw "$usuario NO debe ser administrador: quítalo del grupo Administradores." }

# 2. Segunda capa: negación explícita sobre tu perfil (la primera es que no tiene permiso alguno).
$regla = New-Object Security.AccessControl.FileSystemAccessRule($usuario, 'FullControl', 'None', 'None', 'Deny')
foreach ($p in $prohibidas | Where-Object { Test-Path $_ }) {
  Write-Host "Negando a ${usuario}: $p ..." -NoNewline
  $acl = Get-Acl $p; $acl.AddAccessRule($regla); Set-Acl $p $acl
  Write-Host ' listo'
}

# 3. Carpeta de trabajo: Hermes escribe aquí y tú también la ves.
New-Item -ItemType Directory -Force $trabajo | Out-Null
$acl = Get-Acl $trabajo
foreach ($quien in @($usuario, $dueno)) {
  $acl.AddAccessRule((New-Object Security.AccessControl.FileSystemAccessRule($quien, 'Modify', 'ContainerInherit,ObjectInherit', 'None', 'Allow')))
}
Set-Acl $trabajo $acl
Write-Host "Carpeta de trabajo: $trabajo"

# 4. Comprobación: los permisos efectivos de lince-hermes sobre lo prohibido deben ser nulos.
foreach ($p in $prohibidas | Where-Object { Test-Path $_ }) {
  $niega = (Get-Acl $p).Access | Where-Object { $_.IdentityReference -like "*\$usuario" -and $_.AccessControlType -eq 'Deny' }
  if ($niega) { Write-Host "OK  $p negado a $usuario" -ForegroundColor Green } else { Write-Host "FALLA  $p sin negación" -ForegroundColor Red }
}
Write-Host "`nSiguiente: abre una consola como $usuario con:  runas /user:$usuario powershell"
