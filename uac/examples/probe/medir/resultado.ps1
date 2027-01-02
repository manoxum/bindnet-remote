# Junta ao registo o que a pessoa disse e as horas do guião. Não decide: diz os factos, e o que não conta.

# As linhas de cada execução do programa, com os milissegundos dela.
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

# Quanto tempo um menu esteve à vista com o pedido aberto, e quanto desse tempo o ajudante teria captado.
function Measure-Menu($lines, $from, $to) {
  $menu, $would, $count, $both, $at = $false, $false, 0, 0, $from
  foreach ($line in @($lines | Where-Object { $_.At -le $to }) + @{ At = $to; Text = '' }) {
    if ($menu -and $would -and $line.At -gt $at) { $both += $line.At - [Math]::Max($at, $from) }
    $at = [Math]::Max($line.At, $from)
    if ($line.Text -match '^ecrã do Windows \(LogonUI\): \[(.*)\]$') {
      $now = $Matches[1] -ne ''
      if ($now -and -not $menu -and $line.At -ge $from) { $count++ }
      $menu = $now
    } elseif ($line.Text -match '^captaria: (sim|não)') { $would = $Matches[1] -eq 'sim' }
  }
  @{ Count = $count; Both = $both }
}

function Show-Result($said, $lines) {
  if ($null -eq $said) { return }
  ''
  $runs = Split-Runs $lines
  $run = if ($runs.Count -gt 0) { $runs[0] }
  $counted = @($run.Lines | Where-Object { $_.Text -match '^pedido novo: ' }).Count
  if ($counted -ne $said.Opened) { "ATENÇÃO: abriram-se $($said.Opened) pedidos e contaram-se $counted; outro programa pode ter pedido também" }
  "voz ouvida: $($said.Heard); menus que a pessoa viu: $($said.Menus); pedido ainda lá depois: $($said.Left); fechado: $($said.Who); pedia senha: $($said.Asked); filmou: $($said.Film)"
  foreach ($one in $said.Tries) {
    "PEDIDO: Ctrl+Alt+Del pedido e esperado $($one.Done) de 3 vezes$(if ($one.Problem) { "; problema: $($one.Problem)" })"
    Show-Mouse 'antes do pedido' $one.Control
    Show-Mouse 'com o pedido' $one.Mouse
    if ($null -eq $one.Opened -or $null -eq $run -or $null -eq $run.Clock) { '  INCONCLUSIVO: sem as horas do pedido'; continue }
    $from, $to = ($one.Opened - $run.Clock), ($one.Closed - $run.Clock)
    $then = @($run.Lines | Where-Object { $_.At -ge $from -and $_.At -le $to })
    $keys = @{}
    foreach ($key in 'Ctrl', 'Alt') { $keys[$key] = @($then | Where-Object { $_.Text -eq "${key}: premida" }).Count }
    $menu = Measure-Menu $run.Lines $from $to
    "  aberto dos $from aos $to ms; voz: $(($one.Voice | ForEach-Object { $when, $what = $_ -split ' '; "$what aos $([long]$when - $run.Clock)" }) -join ', ')"
    "  Ctrl $($keys.Ctrl) vez(es), Alt $($keys.Alt) vez(es); LogonUI apareceu $($menu.Count) vez(es); captaria com ele à vista: $($menu.Both) ms"
    if ($menu.Both -gt 0) { '  FALHA a conferir: o ajudante teria captado com um menu à vista' }
    if ($one.Done -gt 0 -and [int]$said.Menus -gt 0 -and $menu.Count -eq 0) { '  POSSÍVEL PARAR: a pessoa viu um menu e não se viu nenhum LogonUI' }
    if ($keys.Ctrl -eq 0 -or $keys.Alt -eq 0) { '  INCONCLUSIVO sem filme: não se registou o Ctrl ou o Alt com o pedido à vista' }
    if ($one.Done -lt 3) { '  INCOMPLETO: não se fizeram as três vezes' }
  }
  'Linhas do rato, para conferir:'
  foreach ($one in $said.Tries) { $one.Control | ForEach-Object { "  antes $_" }; $one.Mouse | ForEach-Object { "  pedido $_" } }
}
