# O que a pessoa faz. Cada pedido nasce desta janela, logo a seguir ao Enter: é ela que está em foco, e o Windows
# mostra-o em vez de o deixar a piscar na barra.

function Open-Prompt {
  # Inofensivo: se for aceite, abre e fecha logo.
  try { Start-Process (Join-Path ([Environment]::SystemDirectory) 'cmd.exe') -Verb RunAs -WindowStyle Hidden -ArgumentList '/c exit' } catch { }
}

# Devolve a hora a que se pediu o bloqueio, ou $null. As falas vão para a janela e não para o resultado.
function Invoke-Steps {
  Write-Host ''
  Write-Host 'PASSO 1, sem nenhum pedido: carregue em Ctrl+Alt+Del, veja se abre o menu do Windows e escolha Cancelar.'
  $without = Read-Host 'O menu abriu? Escreva s ou n e carregue em Enter'
  Write-Host ''
  Write-Host 'PASSO 2: ao carregar em Enter aparece um pedido. COM ELE À VISTA, carregue em Ctrl+Alt+Del.'
  Write-Host 'Se abrir o menu, escolha Cancelar. Depois, se o pedido ainda lá estiver, responda «Não».'
  Read-Host 'Carregue em Enter para abrir o pedido' | Out-Null
  Open-Prompt
  $with = Read-Host 'Com o pedido à vista, o menu abriu? Escreva s ou n e carregue em Enter'
  Write-Host ''
  Write-Host 'PASSO 3: ao carregar em Enter aparece outro pedido. NÃO RESPONDA: ao fim de 10 segundos o Windows bloqueia.'
  Write-Host 'Desbloqueie como costuma. Se o pedido ainda lá estiver, responda «Não».'
  Read-Host 'Carregue em Enter para abrir o pedido' | Out-Null
  $shared = [hashtable]::Synchronized(@{ Closed = $false; At = $null; Done = $null; Ok = $null })
  # À parte, porque esta janela fica presa até o pedido ter resposta.
  $aside = [PowerShell]::Create().AddScript({
      param($shared)
      Add-Type -Namespace Bindnet -Name Screen -MemberDefinition '[DllImport("user32.dll", SetLastError = true)] public static extern bool LockWorkStation();'
      Start-Sleep -Seconds 10
      # Só com o pedido ainda aberto: sem ele, bloquear não media nada.
      if ($shared.Closed -or -not (Get-Process consent -ErrorAction SilentlyContinue)) { return }
      $shared.At = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
      $shared.Ok = [Bindnet.Screen]::LockWorkStation()
      $shared.Done = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    }).AddArgument($shared)
  $waiting = $aside.BeginInvoke()
  Open-Prompt
  $shared.Closed = $true
  $waiting.AsyncWaitHandle.WaitOne(15000) | Out-Null
  $how = Read-Host 'Como desbloqueou? Escreva senha, PIN ou Hello e carregue em Enter'
  $asked = Read-Host 'Os pedidos só tinham «Sim» e «Não», sem pedir senha? Escreva s ou n e carregue em Enter'
  Write-Host 'Obrigado, já acabou. Não precisa de fazer mais nada.'
  @{ At = $shared.At; Done = $shared.Done; Ok = $shared.Ok; Without = $without; With = $with; How = $how; Asked = $asked }
}

# As horas do guião na régua da medição, que traz a hora em que começou.
function Show-Lock($lock, $lines) {
  if ($null -eq $lock) { return }
  ''
  if (-not ($lines -match 'pedidos contados: 2$')) { 'INCONCLUSIVO: não se contaram exatamente dois pedidos; outro programa pode ter pedido também' }
  "menu do Ctrl+Alt+Del sem pedido: $($lock.Without); com o pedido à vista: $($lock.With)"
  "desbloqueio: $($lock.How); pedidos só com Sim e Não: $($lock.Asked)"
  if ($null -eq $lock.At) { 'bloqueio: o pedido já não estava aberto, não se bloqueou'; return }
  $clock = $lines | ForEach-Object { if ($_ -match '^\[\s*(\d+) ms\] rel.gio: (\d+)$') { [long]$Matches[2] - [long]$Matches[1] } } | Select-Object -First 1
  if ($null -eq $clock) { 'bloqueio: pedido, mas o registo não traz a hora'; return }
  $end = $lines | ForEach-Object { if ($_ -match '^\[\s*(\d+) ms\] fim$') { [long]$Matches[1] } } | Select-Object -First 1
  if ($null -eq $end -or $lock.At - $clock -gt $end) { 'INCONCLUSIVO: a medição acabou antes do bloqueio' }
  "bloqueio: pedido aos $($lock.At - $clock) ms, o Windows respondeu $($lock.Ok) aos $($lock.Done - $clock) ms"
}
