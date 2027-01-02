# O que a doca diz de um pedido: as mesmas palavras da janela do Windows. Puro.
ANSWERS, THERE_NOW, UNDERSTOOD, LINKS = 'answer', 'there', 'understood', 'link'


def told(ask, there, now):
    """Título, apoio, estilo, sinal, anel, botões `(texto, estilo, o que faz, se já se pode)` e a prova; `None` sem nada a dizer."""
    shield, away = 'security-high-symbolic', ('Respondo lá', '', THERE_NOW, True)
    if ask.trouble == IDENTITY:
        more = [('Autorizar outra vez', '', LINKS, True)] if ask.linkable else []
        return ('Não dá para confirmar', f'A identidade do {there} mudou. Responda lá, ou autorize outra vez.', 'bad', shield, None, [away] + more, None)
    if ask.trouble == UNKNOWN:
        return ('Não se sabe o resultado', f'O sinal parou a meio. Veja no {there} se ficou autorizado.', 'warn', 'dialog-information-symbolic',
                None, [('Percebi', 'main', UNDERSTOOD, True)], None)
    if not ask.shot:
        return None
    if ask.cramped:
        return ('O pedido não cabe aqui', f'Ficava pequeno demais para se ler. Responda no {there}.', 'warn', shield, None, [away], None)
    armed, arming = ask.phase == ARMED, ask.phase == ARMING
    if ask.local:
        note = f'Alguém está a mexer no {there}. ' + ('Daqui só pode recusar, com a tecla Esc.' if armed else
                                                      'Para recusar daqui, carregue em «Responder» e depois na tecla Esc.')
    elif ask.moving:
        note = 'O pedido ainda estava a mudar. Confira-o e tente outra vez com o rato; a Esc recusa.'
    elif ask.refused:
        note = f'Não contou. Veja o pedido no {there} outra vez e responda com calma.'
    else:
        note = ('Carregue em «Sim» ou «Não». ' if armed else '') + f'Pedido no {there}.'
    title = 'Responda no outro computador' if ask.local else 'Responda no pedido' if armed else 'Permitir este pedido?'
    # Sem texto: guarda o lugar, para «Respondo lá» não saltar para debaixo do rato.
    first = ('', '', None, False) if armed else ('Um instante…' if arming else 'Responder', 'main', ANSWERS, not arming and ask.painted is not None)
    part = 'spin' if arming else max(0, 1 - int(now - ask.since) / LASTS)
    return title, note, '', '', part, [first, away], f'Confirmado  ·  {ask.shot.word}'


LEGIBLE = .8  # mais pequena do que isto pode já não se ler, e ao que não se lê não se responde


def reduced(size, screen, scale):
    """Quanto se reduz a imagem para caber: 1 é em tamanho natural. `screen` em pontos da janela, `scale` píxeis por ponto."""
    across, down = size[0] / scale, size[1] / scale
    most = min(screen[0], 1280) - 2 * 24 - 128 - 2 * 26 - 376
    return min(max(most, 1) / across, max(screen[1] / 2 - 2 * 18 - 32, 1) / down, 1)
