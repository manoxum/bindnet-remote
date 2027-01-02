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

# Pontos numerados e curtos: é para ler de pé, com uma vista de olhos.
function Show-Notice {
  $own = (Get-Process -Id $PID).SessionId
  while ($true) {
    $open = [bool](Get-Process AnyDesk -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $own })
    Show-Step 'ANTES DE COMEÇAR' 'Este teste demora 2 minutos. Precisa de estar sentado a este computador.', '',
      '#1 - Use o ecrã, o rato e o teclado deste computador.',
      "#2 - $(if ($open) { 'O AnyDesk ainda está aberto. Feche-o, por favor.' } else { 'O AnyDesk está fechado. Muito bem.' })",
      '#3 - Desligue a projeção deste ecrã, se estiver ligada.', '',
      'Regista que programas e janelas abrem, quanto do ecrã muda, se usou o rato ou o teclado, se carregou em Ctrl e Alt, e a versão e definições deste Windows.',
      'Não grava imagens, nem o que escreve.',
      'Se alguém estiver ligado de longe, também pelo Bindnet, feche esta janela.'
    if (-not $open) { break }
    Write-Host '  Para fechar o AnyDesk: carregue na seta ^ junto ao relógio, depois com o botão direito no AnyDesk, e em Sair.' -ForegroundColor Yellow
    Write-Host '  Se ele não fechar e ninguém estiver ligado, escreva continuar.'
    $said = (Read-Host '  Quando estiver fechado, carregue em Enter').Trim()
    if ($said -eq 'continuar') { break }
  }
  Read-Host '  Quando estiver pronto, carregue em Enter' | Out-Null
}

# Corre à parte, porque a janela fica presa até o pedido ter resposta: mexe o rato, e depois fala.
$script:aside = {
  param($saw, $voice, $own)
  function Get-Own($name) { @(Get-Process $name -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $own } | ForEach-Object { $_.Id }) }
  function Get-Now { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }
  $before = Get-Own 'consent'
  function Test-Open {
    if ($saw.Stop -or -not (Get-Own 'consent' | Where-Object { $before -notcontains $_ })) { return $false }
    if ($null -eq $saw.Opened) { $saw.Opened = Get-Now }
    $saw.Closed = Get-Now
    $true
  }
  # $false se o pedido se fechar antes.
  function Wait-Open($seconds) {
    $until = (Get-Now) + 1000 * $seconds
    while ((Get-Now) -lt $until) { if (-not (Test-Open)) { return $false }; Start-Sleep -Milliseconds 50 }
    $true
  }
  function Invoke-Say($name) {
    $saw.Voice.Add("$(Get-Now) $name")
    (New-Object Media.SoundPlayer (New-Object IO.MemoryStream (, [byte[]]$voice[$name]))).PlaySync()
  }
  try {
    # Antes do pedido: é com isto que se compara.
    $until = (Get-Now) + 3000
    while ((Get-Now) -lt $until) { $saw.Control.Add([Bindnet.Mouse]::Step()); Start-Sleep -Milliseconds 80 }
    $saw.Ready = $true
    for ($n = 0; $n -lt 300 -and -not (Test-Open); $n++) { if ($saw.Stop) { return }; Start-Sleep -Milliseconds 50 }
    # A secretária segura não se deixa abrir por um programa da pessoa. Dois segundos seguidos, para a janela assentar.
    $since = $null
    while ($null -eq $since -or (Get-Now) - $since -lt 2000) {
      if (-not (Test-Open)) { return }
      if ([Bindnet.Mouse]::Desk() -notlike 'negada*') { $since = $null } elseif ($null -eq $since) { $since = Get-Now }
      if ((Get-Now) - $saw.Opened -gt 15000) { $saw.Problem = 'a secretária segura não apareceu'; break }
      Start-Sleep -Milliseconds 50
    }
    $until = (Get-Now) + 10000
    while ($null -eq $saw.Problem -and (Get-Now) -lt $until) {
      if (-not (Test-Open)) { return }
      $saw.Mouse.Add([Bindnet.Mouse]::Step())
      Start-Sleep -Milliseconds 80
    }
    # Parado de todo antes da voz: o que mexer a seguir é da pessoa.
    if ($null -eq $saw.Problem -and (Wait-Open 1)) {
      Invoke-Say 'ctrl'
      if (-not (Wait-Open 4)) { return }
      for ($n = 0; $n -lt 3; $n++) {
        Invoke-Say 'cad'
        if (-not (Wait-Open 12)) { return }
        # Com um menu ainda aberto não se fala por cima dele.
        for ($m = 0; $m -lt 20 -and (Get-Own 'LogonUI'); $m++) { if (-not (Wait-Open 1)) { return } }
        $saw.Done++
      }
    }
    Invoke-Say 'fim'
    Wait-Open 60 | Out-Null
  } catch { $saw.Problem = "$_" } finally { $saw.Ready = $true }
}

function Invoke-Prompt($voice) {
  # A vírgula: uma lista vazia devolvida sozinha chegava como nada.
  $list = { , [Collections.ArrayList]::Synchronized((New-Object Collections.ArrayList)) }
  $saw = [hashtable]::Synchronized(@{ Stop = $false; Ready = $false; Opened = $null; Closed = $null; Done = 0; Problem = $null; Voice = & $list; Control = & $list; Mouse = & $list })
  $beside = [PowerShell]::Create().AddScript($script:aside.ToString()).AddArgument($saw).AddArgument($voice).AddArgument((Get-Process -Id $PID).SessionId)
  $running = $beside.BeginInvoke()
  while (-not $saw.Ready) { Start-Sleep -Milliseconds 20 }
  if ($null -eq $saw.Problem) { Open-Prompt }
  $saw.Stop = $true
  $running.AsyncWaitHandle.WaitOne(15000) | Out-Null
  $saw
}

function Invoke-Session($voice) {
  $said = @{ Opened = 0; Tries = @() }
  Show-Step 'PASSO 3 de 4 - O TESTE' 'Uma voz vai dizer-lhe o que fazer. Só tem de a seguir.', '',
    '#1 - Carregue em Enter e tire as mãos do rato e do teclado.',
    '#2 - O Windows vai pedir autorização. Não toque em nada até ouvir a voz. O rato mexe-se sozinho, é normal.',
    '#3 - Quando a voz pedir, segure só a tecla Ctrl durante um segundo, e largue.',
    '#4 - Depois, a voz pede três vezes: segure Ctrl e Alt, conte até dois, e carregue em Delete. Se abrir um menu, escolha só Cancelar, nunca «Alterar palavra-passe».',
    '#5 - Quando a voz disser «Já está», carregue em Não.', '',
    'O pedido vai tapar esta janela. Tire-lhe uma foto agora, e filme se quiser.',
    'Se não ouvir a voz, conte 30 segundos desde que vê o pedido, nunca antes. Depois faça os pontos #3 a #5, com 12 segundos entre cada vez.'
  do {
    Read-Host '  Quando estiver pronto, carregue em Enter e tire as mãos' | Out-Null
    $said.Opened++
    $one = Invoke-Prompt $voice
    $said.Tries += $one
    $again = $one.Done -lt 3 -and $said.Opened -lt 2
    if ($again) { Write-Host '  O pedido fechou-se cedo demais. Vamos repetir só mais uma vez.' -ForegroundColor Yellow }
  } while ($again)
  Show-Step 'PASSO 4 de 4 - CONTE-NOS COMO CORREU' 'São poucas perguntas. Responda s para sim e n para não.'
  $said.Heard = Read-Answer '#1 - Com o pedido à frente, ouviu a voz?' 's', 'n'
  $said.Menus = Read-Answer '#2 - Com o pedido à frente, quantas vezes lhe apareceu o menu do Windows?' '0', '1', '2', '3'
  $said.Left = if ($said.Menus -ne '0') { Read-Answer '#2 - Depois de escolher Cancelar, o pedido continuava lá?' 's', 'n' } else { '-' }
  $said.Who = if ((Read-Answer '#3 - Foi você que carregou em Não?' 's', 'n') -eq 's') { 'nao' } else { 'sozinho' }
  $said.Asked = Read-Answer '#4 - O Windows pediu-lhe uma senha?' 's', 'n'
  $said.Film = Read-Answer '#5 - Filmou com o telefone?' 's', 'n'
  $said
}
