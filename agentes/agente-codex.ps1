# Lanza Codex (instalado con npm) con los argumentos que le pasa Lince.
# lince.toml lo llama así: powershell -File {orq}/agentes/agente-codex.ps1 exec ...
# Una sola vez, en la terminal: npm install -g @openai/codex
$codex = Get-Command codex.ps1 -CommandType ExternalScript -ErrorAction SilentlyContinue
if (-not $codex) {
    Write-Error 'No encuentro codex.ps1. Instala Codex con: npm install -g @openai/codex'
    exit 1
}
& $codex.Source @args
exit $LASTEXITCODE
