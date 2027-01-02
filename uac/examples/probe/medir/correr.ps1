# Elevado: instala o programa de ensaio, corre-o e deixa o registo nesta pasta. Nada do que existia se apaga.
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$out = Join-Path $here 'resultado.txt'
try {
  $to = Join-Path $env:ProgramFiles 'BindnetUacProbe'
  $data = Join-Path $env:ProgramData 'BindnetUacProbe'
  if (Test-Path $data) { Rename-Item $data ('BindnetUacProbe-' + (Get-Date -Format 'HHmmss')) -ErrorAction Stop }
  New-Item -ItemType Directory -Force $to | Out-Null
  Copy-Item (Join-Path $here 'probe.exe') (Join-Path $to 'probe.exe') -Force -ErrorAction Stop
  Set-Content -Path (Join-Path $here 'pronto.txt') -Value 'pronto' -Encoding utf8
  & (Join-Path $to 'probe.exe') run states 2>&1 | Out-File $out -Encoding utf8
  "codigo $LASTEXITCODE" | Out-File $out -Append -Encoding utf8
} catch { "falhou: $_" | Out-File $out -Append -Encoding utf8 }
