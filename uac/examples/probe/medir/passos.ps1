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
  'O que fica registado: nomes de programas que abram, classes e posições de janelas do Windows, e as horas.'
  'Só nos passos 1 e 2: se Ctrl e Alt estão premidas, quantas vezes houve tecla ou rato (sem dizer quais) e quantos quadrados do ecrã mudam. Nenhuma imagem se guarda.'
  'No passo 3, em que escreve a senha ou o PIN, não se lê nenhuma tecla nem nenhuma imagem.'
  'Se quiser, filme o ecrã com o telefone no passo 2. O vídeo é seu. Pare de filmar antes do passo 3.'
  ''
  'O primeiro pedido de administrador é o que instala a medição, que se apaga no fim: responda «Sim». Aos outros, siga o que diz cada passo.'
  $own = (Get-Process -Id $PID).SessionId
  while ((Get-Process AnyDesk -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $own }) -and
    (Read-Answer 'O AnyDesk está aberto. Saia dele pelo ícone junto ao relógio e carregue em Enter; se não conseguir, confirme que ninguém está ligado e escreva continuar' '', 'continuar') -ne 'continuar') { }
  Read-Host 'Carregue em Enter para começar' | Out-Null
}

# Faz o que se pede e diz quando o pedido apareceu e se fechou, e se entretanto nasceu nesta sessão um LogonUI.
function Watch-While($what) {
  $saw = [hashtable]::Synchronized(@{ Stop = $false; Ready = $false; Opened = $null; Closed = $null; Menu = $false })
  $aside = [PowerShell]::Create().AddScript({
      param($saw, $own)
      function Get-Own($name) { @(Get-Process $name -ErrorAction SilentlyContinue | Where-Object { $_.SessionId -eq $own } | ForEach-Object { $_.Id }) }
      $before = Get-Own 'consent'; $menus = Get-Own 'LogonUI'
      $saw.Ready = $true
      while (-not $saw.Stop) {
        if (Get-Own 'consent' | Where-Object { $before -notcontains $_ }) {
          $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
          if ($null -eq $saw.Opened) { $saw.Opened = $now }
          $saw.Closed = $now
        }
        if (Get-Own 'LogonUI' | Where-Object { $menus -notcontains $_ }) { $saw.Menu = $true }
        Start-Sleep -Milliseconds 50
      }
    }).AddArgument($saw).AddArgument((Get-Process -Id $PID).SessionId)
  $watching = $aside.BeginInvoke()
  while (-not $saw.Ready) { Start-Sleep -Milliseconds 20 }
  $saw.Said = & $what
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

# Passos 1 e 2. Devolve o que se fez; as falas vão para a janela e não para o resultado.
function Invoke-MenuSteps {
  $said = @{ Opened = 0; Tries = @() }
  Show-Step 'PASSO 1 de 3' 'Ainda não há nenhum pedido.', 'Carregue em Ctrl+Alt+Del. Deve abrir o menu do Windows. Deixe-o aberto 5 segundos e escolha Cancelar.'
  $said.First = Watch-While { Read-Answer 'O menu abriu?' 's', 'n' }

  Show-Step 'PASSO 2 de 3' 'Leia tudo antes: o pedido vai tapar esta janela. Se quiser filmar, comece agora.', '1. Aparece um pedido. NÃO carregue em Sim nem em Não.',
    '2. Carregue uma vez só na tecla Ctrl, sozinha, e largue.', '3. Carregue UMA vez em Ctrl+Alt+Del.',
    '4. Se abrir o menu do Windows, deixe-o aberto 5 segundos e escolha Cancelar. Se não abrir, espere 10 segundos.', '5. Só então, se o pedido ainda lá estiver, carregue em Não.'
  do {
    Read-Host 'Carregue em Enter para abrir o pedido' | Out-Null
    $said.Opened++
    $one = Watch-While { Open-Prompt }
    $one.With = Read-Answer 'Com o pedido à vista, o Ctrl+Alt+Del abriu o menu?' 's', 'n'
    $one.Left = if ($one.With -eq 's') { Read-Answer 'Depois de Cancelar, o pedido ainda lá estava?' 's', 'n' } else { '-' }
    $one.Who = (Read-Answer 'Quem fechou o pedido: carregou em Não, ou desapareceu sozinho?' 'nao', 'não', 'sozinho').Replace('ã', 'a')
    $said.Tries += $one
    if ($one.Closed - $one.Opened -lt 8000) { Write-Host 'O pedido esteve aberto menos de 8 segundos: esta vez não conta. Repita, com mais calma.' -ForegroundColor Yellow }
  } while ($said.Opened -lt 3 -and (Read-Answer 'Quer repetir este passo?' 's', 'n') -eq 's')
  $said
}

# Passo 3, já sem a parte que lê teclas e imagem.
function Invoke-LockStep($said) {
  Show-Step 'PASSO 3 de 3' 'PARE DE FILMAR: vai escrever a sua senha ou o PIN.', 'Leia agora: o pedido vai tapar esta janela.',
    'NÃO TOQUE EM NADA, NEM NO RATO NEM NO TECLADO. Ao fim de 5 segundos o Windows bloqueia sozinho.',
    'Desbloqueie como costuma. Só então, se o pedido ainda lá estiver, carregue em Não.', 'Se não bloquear em 20 segundos, carregue em Não.'
  for ($n = 0; $n -lt 3; $n++) {
    Read-Answer 'Para abrir o pedido, escreva espero, carregue em Enter e tire as mãos do teclado' 'espero' | Out-Null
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
}
