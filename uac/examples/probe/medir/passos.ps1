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

function Show-Notice {
  'Dura cerca de dois minutos. Não há senha nem PIN, e o Windows não se bloqueia.'
  ''
  'O que fica registado: nomes de programas que abram, classes e posições de janelas do Windows, e as horas.'
  'Com o pedido à frente: se Ctrl e Alt estão premidas, quantas vezes houve tecla ou rato (sem dizer quais) e quantos quadrados do ecrã mudam. Nenhuma imagem se guarda.'
  'O rato mexe-se sozinho, 1 ponto para cada lado, durante uns segundos. Uma voz deste computador diz o que fazer.'
  'Ninguém pode estar ligado de longe a este computador, nem pelo Bindnet. Se alguém estiver, feche esta janela.'
  'Se quiser, filme o ecrã com o telefone: se o registo falhar, o vídeo serve de prova. O vídeo é seu.'
  ''
  'O primeiro pedido de administrador instala a medição, que se apaga no fim: responda «Sim». Ao segundo, faça só o que a voz disser.'
  $own = (Get-Process -Id $PID).SessionId
  while ((Get-Process AnyDesk -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $own }) -and
    (Read-Answer 'O AnyDesk está aberto. Saia dele pelo ícone junto ao relógio e carregue em Enter; se não conseguir, confirme que ninguém está ligado e escreva continuar' '', 'continuar') -ne 'continuar') { }
  Read-Host 'Carregue em Enter para começar' | Out-Null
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
  Show-Step 'O QUE VAI ACONTECER' 'Leia agora, ou fotografe com o telefone: o pedido vai tapar esta janela.', '',
    '1. Carrega em Enter, TIRA AS MÃOS do rato e do teclado, e aparece um pedido. Não toque em nada até ouvir a voz.',
    '2. A voz diz: «Carregue só na tecla Control, durante um segundo, e largue.»',
    '3. A voz diz TRÊS vezes: «Segure Control e Alt, conte até dois, e carregue em Delete.»',
    '   Se abrir um menu do Windows, escolha só CANCELAR. Nunca «Alterar palavra-passe».',
    '4. A voz diz: «Já está. Carregue em Não.» Só então responda ao pedido.', '',
    'Se não ouvir nada durante 30 segundos, desde que vê o pedido, nunca antes, faça os pontos 2, 3 e 4 por si, com 12 segundos entre cada vez.'
  do {
    Read-Host 'Carregue em Enter e tire as mãos' | Out-Null
    $said.Opened++
    $one = Invoke-Prompt $voice
    $said.Tries += $one
    $again = $one.Done -lt 3 -and $said.Opened -lt 2
    if ($again) { Write-Host 'O pedido fechou-se antes do fim. Repete-se só mais esta vez.' -ForegroundColor Yellow }
  } while ($again)
  $said.Heard = Read-Answer 'Ouviu a voz com o pedido à frente?' 's', 'n'
  $said.Menus = Read-Answer 'Com o pedido à frente, quantas vezes abriu o menu do Windows?' '0', '1', '2', '3'
  $said.Left = if ($said.Menus -ne '0') { Read-Answer 'Depois de Cancelar, o pedido ainda lá estava?' 's', 'n' } else { '-' }
  $said.Who = (Read-Answer 'Quem fechou o pedido: carregou em Não, ou desapareceu sozinho?' 'nao', 'não', 'sozinho').Replace('ã', 'a')
  $said.Asked = Read-Answer 'O pedido pedia uma senha?' 's', 'n'
  $said.Film = Read-Answer 'Filmou?' 's', 'n'
  $said
}
