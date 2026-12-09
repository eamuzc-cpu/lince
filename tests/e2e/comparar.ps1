# Compara dos capturas: cuántos píxeles difieren en más de 12 niveles (v26: el principal debe verse igual que antes).
param([Parameter(Mandatory)][string]$A, [Parameter(Mandatory)][string]$B)
Add-Type -AssemblyName System.Drawing
$x = [System.Drawing.Bitmap]::new((Resolve-Path $A).Path); $y = [System.Drawing.Bitmap]::new((Resolve-Path $B).Path)
if ($x.Width -ne $y.Width -or $x.Height -ne $y.Height) { "tamaños distintos: $($x.Width)x$($x.Height) y $($y.Width)x$($y.Height)"; exit 1 }
$n = 0
for ($j = 0; $j -lt $x.Height; $j++) { for ($i = 0; $i -lt $x.Width; $i++) {
  $p = $x.GetPixel($i, $j); $q = $y.GetPixel($i, $j)
  if ([Math]::Abs($p.R - $q.R) -gt 12 -or [Math]::Abs($p.G - $q.G) -gt 12 -or [Math]::Abs($p.B - $q.B) -gt 12) { $n++ }
} }
"$n píxeles distintos de $($x.Width * $x.Height)"
$x.Dispose(); $y.Dispose()
