# bindnet-remote

Agente de controle remoto do [Bindnet](https://github.com/manoxum/bindnet), em Rust. Partilha rato, teclado, área de
transferência, ecrã, som e ficheiros entre computadores e celulares emparelhados: ao passar
a borda do ecrã, o cursor continua no outro nó.

Corre na sessão gráfica da pessoa, com os direitos dela, e liga-se **diretamente** ao outro
nó. Não se abre à mão: é o programa [bindnet-desktop](https://github.com/manoxum/bindnet-desktop) que o traz dentro, o
lança e lhe entrega os acordos que valem.

## Os dois maiores desafios

Vêm antes de qualquer função nova e nunca se dão por concluídos
([regra completa](https://github.com/manoxum/bindnet/blob/main/AGENTS.md)):

1. **Latência e qualidade**: este é o caminho da imagem, do som, do rato e do teclado: aqui conta cada microssegundo, nos dois sentidos. Meça com `link/bench.rs` antes e depois.
2. **Segurança**: injeta teclas e mostra o ecrã de uma pessoa. O acordo confirma-se ao abrir o canal e cada sessão só faz o que ele diz.

## Estrutura

```
src/main.rs      arranque: lê a configuração e entrega-a ao centro
src/hub/         o centro: uma só fila de acontecimentos decide quem controla quem
src/ipc/         conversa com o bindnet-desktop, uma linha JSON por mensagem
src/wire/        formato da ligação: molduras, aperto de mão e cifra
src/link/        canais até outro nó: prioridades, medição e escolha
src/net/         redes em comum, Bluetooth e USB
src/udp/         imagem, som e controle por UDP, ao lado de um canal TCP (protocolo em p2p/src/near)
src/direct/      internet direta: quando tentar e com quem
p2p/             biblioteca da internet direta (STUN, NAT, QUIC), também para o app Android
src/input/       capturar e injetar rato e teclado; grelha de ecrãs
src/screen/      imagem e som: codificar, enviar e mostrar
src/clipboard/   área de transferência: texto e ficheiros (`files/`)
src/bulk/        ficheiros em blocos confirmados
src/tunnel/      serviços do celular e entre computadores, por cima dos canais
src/phone/       celular controlado por adb
apple/           nomes das bibliotecas do macOS, para ligar sem o SDK
```

## Sistemas

- **Linux**: portais *InputCapture*, *RemoteDesktop* e *ScreenCast* (testado em GNOME com
  Wayland). Imagem e som por GStreamer; área de transferência por `xclip` ou `wl-clipboard`, e as mudanças
  dela (capturas de ecrã) pelo XFixes do XWayland, com o Python do sistema.
- **Windows**: `SendInput` e ganchos de baixo nível; cada monitor conta por si. Imagem e som
  pedem o [GStreamer](https://gstreamer.freedesktop.org/download/) (MSVC, 64 bits), que se
  encontra sozinho. Compila, mas ainda não foi experimentado num Windows real.
- **macOS 13 ou mais recente** (Intel e Apple): CGEvent para o rato e o teclado,
  ScreenCaptureKit e VideoToolbox para a imagem, e o som do próprio sistema; não pede mais
  nada instalado. A pessoa tem de autorizar o Bindnet em «Acessibilidade» e, para mostrar o
  ecrã ou enviar o som, em «Gravação do ecrã». Compila, mas nunca correu num Mac real.
- **Som do computador nos outros nós**: no Linux é uma placa «Bindnet», que se escolhe como
  saída. No Windows e no macOS, onde uma placa pede um controlador assinado, envia-se uma
  cópia de tudo o que toca, que também continua a ouvir-se no computador.
- **Celular**: com o app Android. É controlado por `adb` se houver cabo, e pelo app se não houver.

## Compilar e validar

Rust recente (edição 2024):

```sh
cargo fmt --check && cargo clippy --all-targets && cargo test
```

Sem Rust instalado, o Docker gera os executáveis de Linux e macOS (amd64 e arm64) e de Windows (amd64):

```sh
docker build --output <pasta de saída> .
```

A biblioteca `libbindnet_p2p.so` do app faz-se com `p2p/android/build.sh` (ver o início do ficheiro).

No repositório principal, `kaxf bin build remote-agent` faz o mesmo e deixa-os onde o
`bindnet-desktop` os vai buscar. Os testes não tocam no rato nem na área de transferência.

Para macOS liga-se a partir do Linux com o zig. `apple/symbols.txt` diz em que biblioteca do
sistema está cada função usada, e faz as vezes do SDK da Apple, que não se distribui: uma
função nova do sistema junta-se lá, senão a ligação falha com «undefined symbol». Num Mac com
o Xcode, basta `cargo build --release`.

## Configuração e rede

Não tem ficheiro de configuração nem variáveis próprias: tudo chega pela entrada, do
`bindnet-desktop`, e o estado sai pela saída. Quando ele fecha, o agente termina.

- Porta **8533/TCP**. A firewall tem de a deixar entrar em pelo menos um dos lados.
- Entre computadores, e com o celular, a imagem e o controle passam depois para UDP, numa porta escolhida pelo
  sistema para cada canal e presa ao outro nó. Uma firewall que aceite respostas não precisa de regra; se
  não deixar passar UDP, fica tudo em TCP.
- Internet direta (`p2p`): os dois nós trocam endereços por um gateway, que não leva mais nada, e ligam-se
  por UDP e QUIC. Um servidor STUN (`stun` na configuração; vazio = desligado) diz a cada um como a
  internet o vê, e fica a saber o endereço público dele. Entre dois NAT simétricos, ou onde não haja UDP,
  não abre: continua-se pelo gateway, se o acordo o aceitar.
- Bluetooth: canais RFCOMM 22 (controle) e 23 (serviços).
- Cabo USB: o app chega por `adb reverse` a uma porta de `127.0.0.1` escolhida pelo sistema, que só o cabo
  conhece; na porta 8533 uma ligação do próprio computador é recusada. Uma rede por USB só conta como cabo
  se for Thunderbolt ou se o aparelho também atender o adb. Um adaptador de rede USB é rede.
- O meio decide-se deste lado, pela placa por onde a ligação chegou, e compara-se com o que o outro nó
  assinou: dizer cabo e chegar pela rede é recusado.
- O agente nunca cria redes nem muda rotas, DNS ou o NetworkManager.
- Só aceita quem prove um acordo ou emparelhamento válido; tudo o resto segue cifrado.

## Aperto de mão e latência

- Versão 2 (`src/wire`): as chaves mudam a cada hora, 64 GiB ou 2^32 molduras, sem parar o canal. Cada nó diz no
  `HELLO` que a conhece; dito isso num canal autenticado, a versão 1 fica recusada nesse acordo (guarda-se em
  `handshakes.json`, na pasta privada) e cortar ligações pelo caminho não a traz de volta. Um nó antigo
  continua a ligar-se com a 1; um que volte atrás é recusado e o painel diz porquê.
- Dois nós novos encontram-se na versão 1, abrem logo outro canal na 2 e só então largam o primeiro (no
  Bluetooth, onde só cabe um, fecha-se antes, sem ninguém a usá-lo). Entre computadores, um canal com mais
  de uma hora troca-se da mesma forma por outro com um X25519 novo, quando não há controle nem imagem.
- **Trocar de canal**: `RESUME` diz por onde vai o controle e o número do gesto seguinte. Repetem-se os que a
  resposta a um PING ainda não confirmou, e quem recebe só aceita os do canal anunciado por último, cada um uma
  vez. Um canal calado com gestos por confirmar fecha-se. Os que têm mais de dois segundos sem canal não se fazem.
- **Pedaços**: imagem, ficheiros, serviços e texto copiado grande vão em pedaços de 1 KiB no Bluetooth, 2 KiB no
  cabo, 4 KiB na rede e 8 KiB na internet; os gestos passam entre eles. Atrás de um texto copiado só espera o
  que o possa colar (Ctrl, Insert, cliques).
- **Medir**: com um ficheiro `latency.log` vazio na pasta privada, cada ida e volta medida fica lá numa linha
  (meio, microssegundos, em uso), até 4 MB e sem nomes nem endereços. Apagá-lo desliga.
- Quem liga só ganha um canal depois da primeira moldura válida: um pedido antigo repetido não abre nada.
- O canal do controle é o de menor percentil 95 nas últimas 32 medidas; o estado leva mediana, p95 e amostras.
- Com outro meio por perto a responder, o Bluetooth fica de reserva quase sem falar, porque partilha a antena
  com o Wi-Fi. Volta a medir-se 150 ms depois de o outro se calar.
- `cargo test --release renewal_costs_nothing -- --ignored --nocapture` compara o custo por moldura das duas versões.

## Relação com os outros serviços

- **[desktop](https://github.com/manoxum/bindnet-desktop)**: lança-o e fala com ele (`src/ipc`).
- **[android](https://github.com/manoxum/bindnet-android)**: fala o mesmo protocolo, implementado à parte em Kotlin.
- **[backend](https://github.com/manoxum/bindnet-backend)**: guarda os acordos. Não vê teclas, movimentos nem imagem.

## Documentação

O protocolo, com todas as molduras, está em [controle remoto](https://github.com/manoxum/bindnet/blob/main/docs/SoT/remote-control.md).
[Segurança](https://github.com/manoxum/bindnet/blob/main/docs/SoT/security.md) · [Celular](https://github.com/manoxum/bindnet/blob/main/docs/SoT/mobile.md) · [índice completo](https://github.com/manoxum/bindnet/blob/main/docs/SoT/README.md)

Para contribuir, leia [AGENTS.md](AGENTS.md).
