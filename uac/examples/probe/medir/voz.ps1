# A voz que diz o que fazer com o pedido à frente. Feita neste computador, antes de o pedido abrir, e guardada só em memória.
$script:words = [ordered]@{
  teste = 'Teste de voz. Está a ouvir?'
  ctrl  = 'Carregue só na tecla Control, durante um segundo, e largue.'
  cad   = 'Agora segure Control e Alt, conte até dois, e carregue em Delete. Se abrir um menu, escolha só Cancelar.'
  fim   = 'Já está. Carregue em Não.'
}

# Os mesmos quatro sons, feitos noutro computador com voz em português. Só servem se forem exatamente estes.
$script:sounds = @{
  teste = 'dc79d35eecad2a62ba70168e0f773a31932734f1ead2eb9086c16d86b6ae2b86'
  ctrl  = 'c29d2822fdb253dc0514e8a2941f4ed8554f22bb0153981a2e7d725e648772a9'
  cad   = '6687183013c5f066207ebf5633e3091c3eee7b332e0e6cf61af1422745aabb17'
  fim   = '7b7416dfcfd72fbc740a604403caa7be444e312a2e5d021fed4154a956c1104d'
}

function Read-Voice($folder) {
  $made = @{}
  foreach ($name in $script:words.Keys) {
    $sound = [IO.File]::ReadAllBytes((Join-Path (Resolve-Path -LiteralPath $folder).ProviderPath "$name.wav"))
    $hash = [BitConverter]::ToString([Security.Cryptography.SHA256]::Create().ComputeHash($sound)).Replace('-', '')
    if ($hash -ne $script:sounds[$name]) { throw "o som $name não é o que se fez" }
    $made[$name] = $sound
  }
  $made
}

# Sem voz em português, usa os sons da pasta: não se instala nada neste Windows.
function New-Voice($folder) {
  Add-Type -AssemblyName System.Runtime.WindowsRuntime
  $kind = [Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime]
  $stream = [Windows.Media.SpeechSynthesis.SpeechSynthesisStream, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime]
  $voice = $kind::AllVoices | Where-Object { $_.Language -like 'pt*' } | Sort-Object { $_.Language -ne 'pt-PT' } | Select-Object -First 1
  if ($null -eq $voice) {
    if (-not $folder) { throw 'este Windows não tem uma voz em português: indique -Sons' }
    return Read-Voice $folder
  }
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
