# Mede, num só pedido do UAC, o que o Windows faz com o Ctrl+Alt+Del e se o rato injetado conta como entrada. Corre-se numa
# janela à vista, sem elevação, com a pessoa no teclado deste computador. Não usa a rede nem guarda imagens: lê se Ctrl e Alt
# estão premidas e conta os quadrados do ecrã que mudam.
#   powershell -NoProfile -ExecutionPolicy Bypass -File medir.ps1 -Programa <probe.exe> -Sha256 <o que se acabou de compilar>
param([Parameter(Mandatory)][string]$Programa, [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$Sha256,
  # Os sons já feitos, para um Windows sem voz em português.
  [string]$Sons,
  # Só para testar este guião: a parte elevada corre sem elevação, e por isso falha ao criar a pasta.
  [switch]$SemElevar)
$ErrorActionPreference = 'Stop'
$system = [Environment]::SystemDirectory
$shell = Join-Path $system 'WindowsPowerShell\v1.0\powershell.exe'
. (Join-Path $PSScriptRoot 'maquina.ps1')
. (Join-Path $PSScriptRoot 'voz.ps1')
. (Join-Path $PSScriptRoot 'rato.ps1')
. (Join-Path $PSScriptRoot 'passos.ps1')
. (Join-Path $PSScriptRoot 'resultado.ps1')

# Vai inteiro na linha de comandos: nenhum guião elevado se lê de uma pasta onde a pessoa escreve.
$elevated = @'
$env:PSModulePath = Join-Path $PSHOME 'Modules'
$ErrorActionPreference = 'Stop'
$pipe = New-Object IO.Pipes.NamedPipeClientStream('.', '@PIPE@', [IO.Pipes.PipeDirection]::Out, [IO.Pipes.PipeOptions]::None, [Security.Principal.TokenImpersonationLevel]::Anonymous)
$pipe.Connect(10000)
$out = New-Object IO.StreamWriter($pipe, (New-Object Text.UTF8Encoding($false)))
$out.AutoFlush = $true
# Se a janela da pessoa se fechar, a medição acaba na mesma e limpa-se.
function Send-Line($text) { try { $out.WriteLine([string]$text) } catch { } }
$name = 'BindnetUacProbe-' + [Guid]::NewGuid().ToString('N')
$to = Join-Path ([Environment]::GetFolderPath('ProgramFiles')) $name
$data = Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) $name
$made = $false
function Invoke-Probe($words) {
  & $exe @words 2>&1 | ForEach-Object { Send-Line $_ }
  $done = $LASTEXITCODE
  Send-Line "codigo $done"
  $done -eq 0
}
# A de ProgramData é o programa que a cria, com dono administradores. Outra, ou uma ligação, não se apaga: podia levar a outro sítio.
function Test-Own($folder) {
  try {
    if ([IO.File]::GetAttributes($folder) -band [IO.FileAttributes]::ReparsePoint) { return $false }
    [IO.Directory]::GetAccessControl($folder).GetOwner([Security.Principal.SecurityIdentifier]).Value -eq 'S-1-5-32-544'
  } catch { $false }
}
try {
  # Sem -Force: falha se já existir, e só se apaga o que aqui se criou.
  New-Item -ItemType Directory $to | Out-Null
  $made = $true
  $exe = Join-Path $to 'probe.exe'
  [IO.File]::Copy([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('@SOURCE@')), $exe)
  $read = [IO.File]::OpenRead($exe)
  try { $hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($read)).Replace('-', '') } finally { $read.Dispose() }
  if ($hash -ne '@HASH@') { throw 'o programa copiado não é o que se compilou' }
  try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding($false) } catch { }
  $ErrorActionPreference = 'Continue'
  Invoke-Probe 'run', 'menu', '@PIPE@' | Out-Null
} catch { Send-Line "falhou: $_" } finally {
  $ErrorActionPreference = 'SilentlyContinue'
  if ($made) {
    for ($n = 0; $n -lt 20 -and ((Test-Path -LiteralPath $to) -or (Test-Path -LiteralPath $data)); $n++) {
      Remove-Item -LiteralPath $to -Recurse -Force
      if (Test-Own $data) { Remove-Item -LiteralPath $data -Recurse -Force }
      Start-Sleep -Milliseconds 250
    }
  }
  Send-Line ('pastas apagadas: ' + -not ((Test-Path -LiteralPath $to) -or (Test-Path -LiteralPath $data)))
  try { $out.Dispose() } catch { }
}
'@
$name = 'BindnetUacProbe-' + [Guid]::NewGuid().ToString('N')
$source = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((Resolve-Path -LiteralPath $Programa).ProviderPath))
$elevated = $elevated.Replace('@PIPE@', $name).Replace('@SOURCE@', $source).Replace('@HASH@', $Sha256.ToUpperInvariant())
$encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($elevated))

# Elevada, não mostrava o pedido como a pessoa o vê.
if ((New-Object Security.Principal.WindowsPrincipal ([Security.Principal.WindowsIdentity]::GetCurrent())).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  'abra isto numa janela normal, e não como administrador'; exit 1
}
$voice = New-Voice $Sons
$machine = Show-Machine
if (-not $SemElevar) { Show-Notice }
if (-not (Test-Voice $voice)) { 'sem voz não se mede: nada foi aberto'; exit 1 }
Show-Step 'PASSO 2 de 4 - AUTORIZAR' '#1 - O Windows vai pedir autorização. Desta vez, carregue em Sim.', '', 'É para preparar o teste. No fim, apaga-se tudo sozinho.'
# Largado, a primeira execução para. Se esta janela se fechar, o Windows larga-o.
$guide = New-Object Threading.Mutex($true, "Local\$name")
$pipe = New-Object IO.Pipes.NamedPipeServerStream($name, [IO.Pipes.PipeDirection]::In, 1, [IO.Pipes.PipeTransmissionMode]::Byte, [IO.Pipes.PipeOptions]::Asynchronous)
try {
  $start = @{ FilePath = $shell; WindowStyle = 'Hidden'; ArgumentList = '-NoProfile', '-NonInteractive', '-EncodedCommand', $encoded }
  if (-not $SemElevar) { $start.Verb = 'RunAs' }
  try { Start-Process @start } catch { 'não foi autorizado: não se mediu nada'; exit 1 }
  if (-not $pipe.WaitForConnectionAsync().Wait(20000)) { 'a medição não arrancou'; exit 1 }
  $in = New-Object IO.StreamReader($pipe, [Text.Encoding]::UTF8)
  $lines = New-Object Collections.Generic.List[string]
  # Lê até essa linha; $false se o registo acabar antes.
  function Read-Until($pattern) {
    while ($null -ne ($text = $in.ReadLine())) { $lines.Add($text); if ($text -match $pattern) { return $true } }
    $false
  }
  $said = $null
  if (Read-Until 'espera de um pedido') {
    $said = Invoke-Session $voice
    $guide.ReleaseMutex()
    Show-Step 'ACABOU - OBRIGADO' 'Estou a guardar o resultado. Espere só um momento.'
  }
  Read-Until '^nunca$' | Out-Null
  ''
  $machine
  $lines
  Show-Result $said $lines
  if ($null -eq $said) { exit 1 }
} finally { $pipe.Dispose(); $guide.Dispose() }
