# A voz que diz o que fazer com o pedido à frente. Feita neste computador, antes de o pedido abrir, e guardada só em memória.
$script:words = [ordered]@{
  teste = 'Teste de voz. Está a ouvir?'
  ctrl  = 'Carregue só na tecla Control, durante um segundo, e largue.'
  cad   = 'Agora segure Control e Alt, conte até dois, e carregue em Delete. Se abrir um menu, escolha só Cancelar.'
  fim   = 'Já está. Carregue em Não.'
}

function New-Voice {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $kind = [Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime]
  $stream = [Windows.Media.SpeechSynthesis.SpeechSynthesisStream, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime]
  $voice = $kind::AllVoices | Where-Object { $_.Language -like 'pt*' } | Sort-Object { $_.Language -ne 'pt-PT' } | Select-Object -First 1
  if ($null -eq $voice) { throw 'este Windows não tem uma voz em português' }
  $wait = [WindowsRuntimeSystemExtensions].GetMethods() |
    Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' } | Select-Object -First 1
  $maker = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
  $maker.Voice = $voice
  $made = @{}
  foreach ($name in $script:words.Keys) {
    $task = $wait.MakeGenericMethod($stream).Invoke($null, @($maker.SynthesizeTextToStreamAsync($script:words[$name])))
    $memory = New-Object IO.MemoryStream
    [IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($task.Result).CopyTo($memory)
    $made[$name] = $memory.ToArray()
  }
  $made
}

function Invoke-Voice([byte[]]$sound) { (New-Object Media.SoundPlayer (New-Object IO.MemoryStream (, $sound))).PlaySync() }

function Test-Voice($voice) {
  Show-Step 'PASSO 1 de 4 - O SOM' 'Vai ouvir uma voz. Se não ouvir, aumente o som e escreva n.'
  do {
    Invoke-Voice $voice.teste
    $heard = Read-Answer '#1 - Ouviu a voz?' 's', 'n', 'desistir'
  } while ($heard -eq 'n')
  $heard -eq 's'
}
