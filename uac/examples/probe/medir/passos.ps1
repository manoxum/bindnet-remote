# O que a pessoa faz. Cada pedido nasce desta janela, logo a seguir ao Enter: é ela que está em foco, e o Windows
# mostra-o em vez de o deixar a piscar na barra. O pedido tapa a janela: o que há a fazer diz-se antes de o abrir.

function Open-Prompt {
  # Inofensivo: se for aceite, abre e fecha logo.
  try { Start-Process (Join-Path ([Environment]::SystemDirectory) 'cmd.exe') -Verb RunAs -WindowStyle Hidden -ArgumentList '/c exit' } catch { }
}

# Só aceita uma das respostas: um Enter a mais não conta como resposta.
function Read-Answer($question, $answers) {
  do { $said = (Read-Host "$question [$($answers -join ' / ')]").Trim() } until ($answers -contains $said)
  $said.ToLowerInvariant()
}

# Um passo por ecrã.
function Show-Step($title, $lines) {
  try { Clear-Host } catch { }
  Write-Host "`n==================== $title ====================" -ForegroundColor Yellow
  $lines | ForEach-Object { Write-Host "  $_" }
  Write-Host ''
}

# Abre o pedido e diz quando apareceu, quando se fechou e se entretanto correu o ecrã do Windows (LogonUI).
function Watch-Prompt {
  $saw = [hashtable]::Synchronized(@{ Stop = $false; Opened = $null; Closed = $null; Menu = $false })
  $aside = [PowerShell]::Create().AddScript({
      param($saw)
      while (-not $saw.Stop) {
        $names = @(Get-Process consent, LogonUI -ErrorAction SilentlyContinue | ForEach-Object { $_.ProcessName })
        if ($null -eq $saw.Opened -and $names -contains 'consent') { $saw.Opened = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
        if ($null -ne $saw.Opened -and $names -contains 'LogonUI') { $saw.Menu = $true }
        Start-Sleep -Milliseconds 50
      }
    }).AddArgument($saw)
  $watching = $aside.BeginInvoke()
  Open-Prompt
  $saw.Closed = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  $saw.Stop = $true
  $watching.AsyncWaitHandle.WaitOne(5000) | Out-Null
  $saw
}

# Abre o pedido e bloqueia o Windows 5 s depois, se ele ainda estiver aberto.
function Invoke-Lock {
  $shared = [hashtable]::Synchronized(@{ Closed = $false; At = $null; Done = $null; Ok = $null })
  # À parte, porque esta janela fica presa até o pedido ter resposta.
  $aside = [PowerShell]::Create().AddScript({
      param($shared)
      Add-Type -Namespace Bindnet -Name Screen -MemberDefinition '[DllImport("user32.dll", SetLastError = true)] public static extern bool LockWorkStation();'
      # Conta desde que o pedido existe, e não desde o Enter.
      for ($n = 0; $n -lt 100 -and -not $shared.Closed -and -not (Get-Process consent -ErrorAction SilentlyContinue); $n++) { Start-Sleep -Milliseconds 100 }
      Start-Sleep -Seconds 5
      # Só com o pedido ainda aberto: sem ele, bloquear não media nada.
      if ($shared.Closed -or -not (Get-Process consent -ErrorAction SilentlyContinue)) { return }
      $shared.At = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
      $shared.Ok = [Bindnet.Screen]::LockWorkStation()
      $shared.Done = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
    }).AddArgument($shared)
  $waiting = $aside.BeginInvoke()
  Open-Prompt
  $shared.Closed = $true
  $waiting.AsyncWaitHandle.WaitOne(20000) | Out-Null
  $shared
}

# Devolve o que se fez, para juntar ao registo. As falas vão para a janela e não para o resultado.
function Invoke-Steps {
  $said = @{ Opened = 0; Tries = @() }
  Show-Step 'PASSO 1 de 3' 'Ainda não há nenhum pedido.', 'Carregue em Ctrl+Alt+Del. Deve abrir o menu do Windows. Escolha Cancelar.'
  $said.Without = Read-Answer 'O menu abriu?' 's', 'n'

  Show-Step 'PASSO 2 de 3' 'Leia tudo antes: o pedido vai tapar esta janela.', '1. Aparece um pedido. NÃO carregue em Sim nem em Não.',
    '2. Carregue UMA vez em Ctrl+Alt+Del e conte até 3.', '3. Se abrir o menu do Windows, deixe-o aberto 5 segundos e só depois escolha Cancelar.', '4. Só então, se o pedido ainda lá estiver, carregue em Não.'
  do {
    Read-Host 'Carregue em Enter para abrir o pedido' | Out-Null
    $said.Opened++
    $saw = Watch-Prompt
    $with = Read-Answer 'Com o pedido à vista, o Ctrl+Alt+Del abriu o menu?' 's', 'n'
    $left = if ($with -eq 's') { Read-Answer 'Depois de Cancelar, o pedido ainda lá estava?' 's', 'n' } else { '-' }
    $who = Read-Answer 'Quem fechou o pedido: carregou em Não, ou desapareceu sozinho?' 'nao', 'sozinho'
    $said.Tries += @{ With = $with; Left = $left; Who = $who; Saw = $saw }
    if ($with -eq 's' -and -not $saw.Menu) { Write-Host 'Atenção: o computador não registou nenhum menu enquanto o pedido esteve aberto. Convém repetir, com mais calma.' -ForegroundColor Yellow }
    elseif ($saw.Closed - $saw.Opened -lt 3000) { Write-Host 'O pedido esteve aberto menos de 3 segundos. Convém repetir, com mais calma.' -ForegroundColor Yellow }
  } while ($said.Opened -lt 3 -and (Read-Answer 'Quer repetir este passo?' 's', 'n') -eq 's')

  Show-Step 'PASSO 3 de 3' 'Aparece outro pedido.', 'Leia agora: o pedido vai tapar esta janela.', 'NÃO TOQUE EM NADA, NEM NO RATO NEM NO TECLADO.', 'Ao fim de 5 segundos o Windows bloqueia sozinho.',
    'Desbloqueie como costuma. Só então, se o pedido ainda lá estiver, carregue em Não.'
  for ($n = 0; $n -lt 3; $n++) {
    Read-Answer 'Para abrir o pedido, escreva espero e carregue em Enter' 'espero' | Out-Null
    $said.Opened++
    $said.Lock = Invoke-Lock
    if ($null -ne $said.Lock.At) { break }
    Write-Host 'O pedido fechou-se antes do bloqueio. Vamos repetir: desta vez não carregue em nada.' -ForegroundColor Yellow
  }
  if ($null -ne $said.Lock.At) {
    $said.How = Read-Answer 'Como desbloqueou?' 'senha', 'pin', 'hello'
    $said.Left = Read-Answer 'Depois de desbloquear, o pedido ainda lá estava?' 's', 'n'
  }
  $said.Asked = Read-Answer 'Os pedidos só tinham Sim e Não, sem pedir senha?' 's', 'n'
  Write-Host 'Obrigado, já acabou. Espere só pelo resultado.'
  $said
}

# As horas do guião na régua da medição, que traz a hora em que começou.
function Show-Lock($said, $lines) {
  if ($null -eq $said) { return }
  ''
  if (-not ($lines -match "pedidos contados: $($said.Opened)$")) { "INCONCLUSIVO: abriram-se $($said.Opened) pedidos e contaram-se outros; outro programa pode ter pedido também" }
  "menu do Ctrl+Alt+Del sem pedido: $($said.Without)"
  "desbloqueio: $($said.How); pedido ainda lá depois: $($said.Left); pedidos só com Sim e Não: $($said.Asked)"
  $clock = $lines | ForEach-Object { if ($_ -match '^\[\s*(\d+) ms\] rel.gio: (\d+)$') { [long]$Matches[2] - [long]$Matches[1] } } | Select-Object -First 1
  foreach ($one in $said.Tries) {
    if ($null -eq $one.Saw.Opened) { "INCONCLUSIVO: o guião não viu o pedido deste passo" ; continue }
    "Ctrl+Alt+Del com o pedido à vista (dos $($one.Saw.Opened - $clock) aos $($one.Saw.Closed - $clock) ms): menu $($one.With); LogonUI visto pelo guião: $($one.Saw.Menu); pedido ainda lá depois: $($one.Left); fechado: $($one.Who)"
    if (($one.With -eq 's') -ne $one.Saw.Menu) { 'CONTRADIÇÃO neste passo: a resposta e o registo não batem certo' }
  }
  $lock = $said.Lock
  if ($null -eq $lock.At) { 'INCONCLUSIVO: o pedido já não estava aberto, não se bloqueou'; return }
  if ($null -eq $clock) { 'INCONCLUSIVO: bloqueio pedido, mas o registo não traz a hora'; return }
  $end = $lines | ForEach-Object { if ($_ -match '^\[\s*(\d+) ms\] fim$') { [long]$Matches[1] } } | Select-Object -First 1
  if ($null -eq $end -or $lock.At - $clock -gt $end) { 'INCONCLUSIVO: a medição acabou antes do bloqueio' }
  "bloqueio: pedido aos $($lock.At - $clock) ms, o Windows respondeu $($lock.Ok) aos $($lock.Done - $clock) ms"
}
