# Junta ao registo o que a pessoa disse e as horas do guião. Não decide: diz os factos, e o que não conta.

# As linhas de cada execução, com os milissegundos dela: [0] passos 1 e 2, [1] passo 3.
function Split-Runs($lines) {
  $runs = @()
  foreach ($line in $lines) {
    if ($line -notmatch '^\[\s*(\d+) ms\] (.*)$') { continue }
    $at, $text = [long]$Matches[1], $Matches[2]
    if ($text -match '^passos? \d') { $runs += @{ Clock = $null; Lines = @() } }
    if ($runs.Count -eq 0) { continue }
    if ($text -match '^rel.gio: (\d+)$') { $runs[-1].Clock = [long]$Matches[1] - $at }
    $runs[-1].Lines += @{ At = $at; Text = $text }
  }
  , $runs
}

function Show-Result($said, $lines) {
  if ($null -eq $said) { return }
  ''
  $runs = Split-Runs $lines
  $counted = @($runs | ForEach-Object { $_.Lines } | Where-Object { $_.Text -match '^pedido novo: ' }).Count
  if ($counted -ne $said.Opened) { "INCONCLUSIVO: abriram-se $($said.Opened) pedidos e contaram-se $counted; outro programa pode ter pedido também" }
  "PASSO 1, sem pedido: menu $($said.First.Said); LogonUI visto pelo guião: $($said.First.Menu)"
  if ($said.First.Said -ne 's') { 'INCONCLUSIVO: sem pedido, o Ctrl+Alt+Del também não abriu o menu; as teclas podem não ter chegado' }
  if (-not $said.First.Menu) { 'ATENÇÃO: no passo 1 não se viu o LogonUI; a falta dele no passo 2 não prova nada' }

  foreach ($one in $said.Tries) {
    if ($null -eq $one.Opened -or $runs.Count -eq 0 -or $null -eq $runs[0].Clock) { 'INCONCLUSIVO: PASSO 2 sem as horas do pedido'; continue }
    $from, $to = ($one.Opened - $runs[0].Clock), ($one.Closed - $runs[0].Clock)
    "PASSO 2, pedido dos $from aos $to ms: menu $($one.With); LogonUI visto pelo guião: $($one.Menu); pedido ainda lá depois: $($one.Left); fechado: $($one.Who)"
    $then = @($runs[0].Lines | Where-Object { $_.At -ge $from -and $_.At -le $to } | ForEach-Object { $_.Text })
    $keys = 'Ctrl', 'Alt' | ForEach-Object { "$_ $(@($then -eq "$_`: premida").Count) vez(es)" }
    "  teclas: $($keys -join ', '); «captaria: sim» em $(@($then -match '^captaria: sim').Count) mudança(s), «não» em $(@($then -match '^captaria: não').Count)"
    if ($to - $from -lt 8000) { '  INCONCLUSIVO: o pedido esteve aberto menos de 8 segundos' }
    if ($then -notcontains 'Ctrl: premida' -or $then -notcontains 'Alt: premida') { '  INCONCLUSIVO: não se registou o Ctrl ou o Alt com o pedido à vista' }
    if ($one.With -eq 's' -and -not $one.Menu) { '  POSSÍVEL PARAR: a pessoa viu o menu e não se viu nenhum LogonUI' }
  }

  $lock = $said.Lock
  if ($null -eq $lock) { 'INCONCLUSIVO: o passo 3 não se fez'; return }
  "PASSO 3: desbloqueio: $($said.How); pedido ainda lá depois: $($said.Left); pedidos só com Sim e Não: $($said.Asked)"
  if ($null -eq $lock.At) { 'INCONCLUSIVO: o pedido já não estava aberto, não se bloqueou'; return }
  $run = if ($runs.Count -eq 2) { $runs[1] }
  if ($null -eq $run -or $null -eq $run.Clock) { 'INCONCLUSIVO: bloqueio pedido, mas o registo não traz a hora'; return }
  $end = $run.Lines | Where-Object { $_.Text -eq 'fim' } | Select-Object -First 1
  if ($null -eq $end -or $lock.At - $run.Clock -gt $end.At) { 'INCONCLUSIVO: a medição acabou antes do bloqueio' }
  if (-not $lock.Ok) { 'INCONCLUSIVO: o Windows recusou o bloqueio' }
  "bloqueio: pedido aos $($lock.At - $run.Clock) ms, o Windows respondeu $($lock.Ok) aos $($lock.Done - $run.Clock) ms"
}
