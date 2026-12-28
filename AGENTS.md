# Instruções para agentes — bindnet-remote

Agente de controle remoto do Bindnet, em Rust. Captura e injeta rato e teclado na sessão de uma
pessoa e atende ligações da rede: um erro aqui é uma falha de segurança.

Este ficheiro chega para trabalhar aqui sem mais nada aberto. Leia também o
[README.md](README.md) (o que é, estrutura e comandos). O comportamento do produto está
nos documentos SoT do [repositório principal](https://github.com/manoxum/bindnet); se mudar comportamento, o
documento correspondente tem de mudar também.

## Os dois maiores desafios

Vêm antes de qualquer função nova e nunca se dão por concluídos
([regra completa](https://github.com/manoxum/bindnet/blob/main/AGENTS.md)):

1. **Latência e qualidade**: este é o caminho da imagem, do som, do rato e do teclado: aqui conta cada microssegundo, nos dois sentidos. Meça com `link/bench.rs` antes e depois.
2. **Segurança**: injeta teclas e mostra o ecrã de uma pessoa. O acordo confirma-se ao abrir o canal e cada sessão só faz o que ele diz.

Quem mexer no caminho da imagem, do som ou do controle mede **antes e depois**; se piorar, não se entrega.

## Nunca sem confirmação do utilizador

- **Correr o agente na sessão da pessoa** com acordos ligados: captura e injeta de verdade, e
  o sistema abre pedidos de permissão. Avise e espere pela resposta.
- **Usar `adb`** num celular ligado.
- **Mudar a disposição dos monitores do GNOME.** Um `ApplyMonitorsConfig` depois de um
  monitor virtual ter saído derruba a sessão gráfica inteira, com tudo o que estiver aberto.

Para ensaios com um GNOME ou D-Bus à parte, dê-lhes um `XDG_RUNTIME_DIR` próprio; partilhar o
da pessoa desmonta-lhe o portal de documentos.

## Segurança

- Corre com os direitos da pessoa, **nunca como root**, e só usa os portais do sistema no
  Linux: não abra dispositivos diretamente para fugir aos pedidos de permissão. No macOS,
  as autorizações «Acessibilidade» e «Gravação do ecrã» pedem-se e explicam-se, nunca se contornam.
- **Sem acordo válido não há ligação.** O aperto de mão usa uma chave efémera por ligação e
  prova o acordo; não aceite atalhos, nem em modo de teste. Papel igual ao próprio recusa-se.
- O agente nunca recebe a sessão do painel nem a chave do emparelhamento: só as chaves
  derivadas de cada acordo. Chaves, texto copiado e teclas **nunca** vão para logs.
- O sentido do acordo respeita-se do lado que recebe: um nó «só para projetar» ou sem
  controle não mexe em nada aqui, mande o que mandar.
- **Internet direta:** o que não vem de um endereço do outro nó deita-se fora antes da biblioteca QUIC, e
  nunca se escreve QUIC nem criptografia aqui. Tudo o que toca na biblioteca corre no fio dela
  (`bindnet_p2p::home`): uma falha lá não pode terminar o agente. Endereços e certificados
  nunca vão para logs nem para o estado.
- Um gateway que só apresenta (só `p2p` aceite) não leva mais nada do que HELLO, PING, PONG e ROUTES.
- O túnel de serviços só chega a `127.0.0.1:443`. Não o generalize a outros destinos.
- O que se disse num canal autenticado (`src/wire/pacts.rs`) nunca recua por causa de uma recusa. Só imagem,
  ficheiros, serviços e texto copiado podem vir em pedaços, cada um com o seu limite.
- `src/wire/conn/vector.rs` e o `VectorTest` do app têm os mesmos bytes: mudam os dois ou nenhum.
- Tamanhos e campos que chegam da rede validam-se antes de reservar memória ou agir.
- A página do ecrã é servida em `127.0.0.1`, com endereço de uso único.

## Comportamento a preservar

- **Nenhum gesto se perde nem se repete ao trocar de canal** (`src/link/queue/trail.rs`, `src/link/set/inlet.rs`):
  um PING sai sempre atrás dos gestos já enviados, porque a resposta é o que os confirma.
- **As teclas têm sempre prioridade**, depois imagem e som, e por fim os ficheiros. Nada pode
  atrasar o controle.
- Desligar, encerrar ou perder a ligação **larga todas as teclas** do outro lado.
  Ctrl+Alt+Home traz sempre o rato de volta.
- Um canal que cai passa a vez a outro sem recomeçar ficheiros nem serviços.
- `ApplyMonitorsConfig` só se chama pelo caminho que já verifica se algum monitor virtual
  saiu, e retirar um monitor deixa sempre essa marca (`src/input/portal/layout`). Na dúvida,
  não se mexe na disposição.
- Um só fio de execução (`current_thread`): nenhuma operação pode bloquear.
- Os testes não abrem janelas nem tocam no rato, no teclado ou na área de transferência.

## Convenções

- **Identificadores em inglês** (ficheiros, funções, variáveis, campos JSON, colunas SQL);
  **texto para pessoas em português** (comentários, logs, erros, interface, documentação).
- `rustfmt.toml` define o formato (linhas até 160 colunas). Mensagens para `stderr` em
  português; a saída normal é só para as linhas JSON do `src/ipc`.
- O que muda de sistema para sistema fica em módulos próprios, atrás da mesma interface.
- Dependências novas só com motivo forte: o agente tem de ser pequeno e atende a rede. Não
  escreva criptografia própria nem `unsafe` fora das chamadas ao sistema.
- As regras puras de `mac/` também se testam no Linux: ponha aí o que não depender do sistema.
  Nunca traga o SDK da Apple para o repositório ou para a imagem; ver `apple/` no README.
- **Máximo de 150 linhas por ficheiro de implementação**, testes incluídos. Se passar, divida
  por responsabilidade; não comprima linhas nem corte comentários úteis.
- **Código por domínios, máximo de 10 ficheiros por pasta** (subpastas não contam). Ao
  chegar a 10, crie subdomínios com nome de negócio, em quantos níveis forem precisos;
  nada de `utils`, `misc` ou `part2`. Ficheiros que a ferramenta obriga a ter na raiz,
  código gerado e de terceiros ficam de fora.
- **Uma responsabilidade por ficheiro e função.** Antes de escrever algo novo, procure o
  que já existe e reutilize-o.
- Sem abstrações, opções ou configuração especulativas: isto é uma instalação única, não
  um produto multi-inquilino.
- Documentação: `README.md`, `AGENTS.md` e `CLAUDE.md` na raiz; o resto em `docs/`.

Para ver o que passa dos limites (nenhuma alteração pode acrescentar itens à lista):

```sh
S='\.(rs|sh)$'
git ls-files -co --exclude-standard | grep -E "$S" | xargs wc -l | awk '$1 > 150 && $2 != "total"'
git ls-files -co --exclude-standard | grep -E "$S" | sed 's|/[^/]*$||' | sort | uniq -c | awk '$1 > 10'
```

## Compatibilidade entre Bindnets — obrigatório em toda alteração

Dois Bindnets de versões diferentes têm de continuar a trabalhar juntos. `MIN_COMPATIBLE` é
a versão mais antiga com que este código ainda interopera; é manual e só quem altera o
código o mantém certo. Vive no repositório principal (`x-bindnet-compat`, em
`docker-compose.services.yml`). Antes de dar **qualquer** tarefa por concluída:

1. **Veja o que muda entre dois nós.** Conta aqui tudo o que está em `src/wire`, `src/tunnel` e
   `src/bulk`: aperto de mão, derivação de chaves, tipos e campos das molduras, porta 8533,
   canais e identificadores Bluetooth. O outro lado pode ser um agente **ou um app Android**
   mais antigo.
2. **Decida até onde recua**, nos dois sentidos (novo com antigo e antigo com novo). Campo
   opcional novo ou rota antiga mantida não quebram; campo obrigatório novo, rota retirada
   ou significado diferente quebram. Prefira mudanças aditivas.
   Um tipo de moldura desconhecido ignora-se e um campo JSON novo é opcional: use isso, e só
   envie o que é novo a quem o anunciou no `HELLO`.
3. **Com quebra**, suba `MIN_COMPATIBLE` para a primeira versão que já tem a mudança; sem
   quebra, deixe-o. Nunca acima da versão em uso. Versões têm 4 segmentos (`v1.0.1.0`).
4. **Registe sempre**, mesmo «sem impacto no protocolo entre nós»: no Histórico de
   `docs/SoT/compatibility.md` e numa linha `Compatibilidade:` do `CHANGELOG.md`, ambos no
   repositório principal. Se só tiver este repositório aberto, entregue o texto pronto na
   resposta e diga que falta registá-lo lá.
5. **Diga o resultado na resposta final**: `MIN_COMPATIBLE` mantido em `vX`, ou alterado de
   `vX` para `vY`, e porquê.

Regra completa: [compatibility.md](https://github.com/manoxum/bindnet/blob/main/docs/SoT/compatibility.md).

Uma mudança no protocolo pede também: a tabela de molduras em `docs/SoT/remote-control.md` e
o `core/` do `bindnet-android`. Uma mudança em `src/ipc` pede o `internal/remote` do
`bindnet-desktop`; aceite campos em falta, porque os dois podem não ser da mesma versão.

## Validar

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets && cargo test --workspace
```

Sem Rust, `docker build .` confirma pelo menos que compila para os cinco alvos, mas não corre
os testes: diga-o na resposta. O que depende de portais, Bluetooth, GStreamer, de um
Windows ou de um Mac real só se dá por verificado depois de experimentado.

## Commits

- Só quando o utilizador pedir. Autor e committer são **exclusivamente** os do git já
  configurado: não mude `user.name`/`user.email` nem use `--author`.
- Sem `Co-Authored-By`, «Generated with» nem qualquer menção a ferramentas de IA em
  commits, pull requests, código ou documentação, mesmo que a ferramenta o sugira.
- Título curto e corpo explicativo. Se for preciso reescrever o que já foi enviado, peça
  confirmação e use `--force-with-lease`, nunca `--force`.
- **Este repositório é público.** Nunca commite `.env*`, senhas, tokens, chaves, dados
  pessoais, nomes de máquina, caminhos pessoais nem IPs de uma rede real, incluindo em
  testes e exemplos.

## Dentro do repositório principal

Este repositório é o submódulo `services/bindnet-remote` de [bindnet](https://github.com/manoxum/bindnet). Quando se trabalha lá:

- o `AGENTS.md` da raiz também se aplica, e em caso de dúvida vale a regra mais cautelosa;
- uma alteração aqui pede **dois commits**: primeiro neste submódulo (num ramo, não em
  `HEAD` solto) e depois, no principal, o do novo ponteiro. Envie o submódulo antes do
  principal, para o ponteiro nunca indicar um commit que ninguém consegue obter;
- mudanças que tocam em vários serviços são um commit em cada submódulo e um só no principal;
- `docker compose up`, `down` e `restart` mexem na rede de uma máquina real, com pessoas
  ligadas: **nunca sem confirmação do utilizador**.
- depois de mudar o agente, `kaxf bin build remote-agent` e uma nova compilação do programa de
  computador são precisos para a mudança chegar a alguém.
