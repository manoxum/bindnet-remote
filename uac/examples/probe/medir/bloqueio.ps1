# Sem elevação: 20 s para experimentar Ctrl+Alt+Del sem pedido; depois um pedido inofensivo («cmd /c exit») e, 20 s mais tarde, o bloqueio do Windows.
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
Remove-Item (Join-Path $here 'pronto.txt'), (Join-Path $here 'resultado.txt') -ErrorAction SilentlyContinue
try { $main = Start-Process powershell.exe -Verb RunAs -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File',"`"$here\correr.ps1`"" } catch { 'não foi autorizado'; exit 1 }
for ($n = 0; $n -lt 60 -and -not (Test-Path (Join-Path $here 'pronto.txt')); $n++) { Start-Sleep -Milliseconds 250 }
if (-not (Test-Path (Join-Path $here 'pronto.txt'))) { 'a medição não arrancou: não se abre nem se bloqueia nada'; exit 1 }
Start-Sleep -Seconds 23
$ask = "try { Start-Process cmd.exe -Verb RunAs -WindowStyle Hidden -ArgumentList '/c exit' } catch { }"
$asking = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile','-Command',$ask
Start-Sleep -Seconds 20
# Só com o pedido ainda aberto: sem ele, bloquear não media nada.
if ($asking.HasExited) { 'o pedido fechou-se antes do bloqueio: não se bloqueou' } else {
  Add-Type -Namespace Bindnet -Name Screen -MemberDefinition '[DllImport("user32.dll", SetLastError = true)] public static extern bool LockWorkStation();'
  'bloqueio pedido ao Windows: ' + [Bindnet.Screen]::LockWorkStation()
}
$main.WaitForExit(200000) | Out-Null
Get-Content (Join-Path $here 'resultado.txt') -Encoding utf8
