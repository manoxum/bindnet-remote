# Mede o que o Windows faz com Ctrl+Alt+Del e com o bloqueio durante um pedido do UAC. Corre-se numa janela à vista,
# sem elevação, com a pessoa no teclado deste computador. Não capta imagens nem teclas e não usa a rede.
#   powershell -NoProfile -ExecutionPolicy Bypass -File medir.ps1 -Programa <probe.exe> -Sha256 <o que se acabou de compilar>
param([Parameter(Mandatory)][string]$Programa, [Parameter(Mandatory)][ValidatePattern('^[0-9A-Fa-f]{64}$')][string]$Sha256,
  # Só para testar este guião: a parte elevada corre sem elevação, e por isso falha ao criar a pasta.
  [switch]$SemElevar)
$ErrorActionPreference = 'Stop'
$system = [Environment]::SystemDirectory
$shell = Join-Path $system 'WindowsPowerShell\v1.0\powershell.exe'
. (Join-Path $PSScriptRoot 'maquina.ps1')
. (Join-Path $PSScriptRoot 'passos.ps1')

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
  & $exe run states 2>&1 | ForEach-Object { Send-Line $_ }
  Send-Line "codigo $LASTEXITCODE"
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

Show-Machine
if (-not $SemElevar) {
  ''
  'São três pedidos de administrador. Ao primeiro responda «Sim»: é o que instala a medição, que se apaga no fim.'
  while ((Get-Process AnyDesk -ErrorAction SilentlyContinue) -and (Read-Answer 'O AnyDesk está a correr. Feche-o e carregue em Enter, ou escreva continuar' '', 'continuar') -ne 'continuar') { }
  Read-Host 'Carregue em Enter para começar' | Out-Null
}
$pipe = New-Object IO.Pipes.NamedPipeServerStream($name, [IO.Pipes.PipeDirection]::In, 1, [IO.Pipes.PipeTransmissionMode]::Byte, [IO.Pipes.PipeOptions]::Asynchronous)
try {
  $start = @{ FilePath = $shell; WindowStyle = 'Hidden'; ArgumentList = '-NoProfile', '-NonInteractive', '-EncodedCommand', $encoded }
  if (-not $SemElevar) { $start.Verb = 'RunAs' }
  try { Start-Process @start } catch { 'não foi autorizado: não se mediu nada'; exit 1 }
  if (-not $pipe.WaitForConnectionAsync().Wait(20000)) { 'a medição não arrancou'; exit 1 }
  $in = New-Object IO.StreamReader($pipe, [Text.Encoding]::UTF8)
  $ready = $false
  while (-not $ready -and $null -ne ($text = $in.ReadLine())) { $text; $ready = $text -match 'espera de um pedido' }
  $lock = $null
  if ($ready) { $lock = Invoke-Steps }
  ''
  $lines = @(while ($null -ne ($text = $in.ReadLine())) { $text })
  $lines
  Show-Lock $lock $lines
  if (-not $ready) { exit 1 }
} finally { $pipe.Dispose() }
