# O que se diz à volta do orbe, em cada ponto do desbloqueio.
RETRY, FINE = 'retry', 'fine'


def remains(count):
    return 'Resta 1 tentativa.' if count == 1 else f'Restam {count} tentativas.'


def latched(latch, there):
    """Título, texto, tom, sinal, e os botões: (texto, estilo, o que faz)."""
    fine = (('Percebi', 'main', FINE),)
    if not latch.shows():
        return None
    if latch.phase == SHUT:
        return 'Está bloqueado', f'O {there} espera pelo PIN do Windows.', '', 'system-lock-screen-symbolic', ()
    if latch.phase == CHECKING:
        return 'A confirmar…', f'Para ter a certeza de que é mesmo o {there}.', '', '', (('Cancelar', '', FINE),)
    if latch.phase == SENDING:
        return 'A desbloquear…', there, '', '', ()
    if latch.phase == TYPING:
        note = {WRONG: f'Não desbloqueou. {remains(latch.left)}', UNTRIED: f'Não se escreveu lá nada: alguém mexeu no computador, ou o ecrã não respondeu. {remains(latch.left)}'}
        about = note.get(latch.how, f'O ecrã do {there} fica à vista de quem lá estiver. {remains(latch.left)}')
        return 'PIN do Windows, só algarismos', about, '', '', (('Cancelar', '', FINE),)
    return {
        CLOSED: ('Já não está à espera do PIN', 'O que tenha escrito aqui apagou-se.', '', 'dialog-information-symbolic', fine),
        PAUSED: ('O PIN apagou-se', 'Passou um minuto sem escrever.', '', 'dialog-information-symbolic', (('Escrever outra vez', 'main', RETRY), ('Deixar', '', FINE))),
        UNTRIED: ('Não se escreveu lá nada', 'Alguém mexeu no computador, ou o ecrã não respondeu.', '', 'avatar-default-symbolic', (('Tentar de novo', 'main', RETRY), ('Deixar', '', FINE))),
        SPENT: ('Não há mais tentativas daqui', f'Desbloqueie no próprio {there}.', 'bad', 'system-lock-screen-symbolic', fine),
        UNSURE: ('Não se sabe se desbloqueou', f'Ficou sem resposta. Veja como ficou o {there}; esta tentativa pode ter contado.', 'warn', 'dialog-question-symbolic', fine),
        FAR: ('Só na mesma rede', 'Está ligado de longe. Daqui não se pode desbloquear.', '', 'network-wired-symbolic', fine),
        UNLINKED: ('Falta autorizar', f'O {there} ainda não deixa desbloquear daqui. Autorize lá este computador, uma só vez.', '', 'security-medium-symbolic', fine),
        SILENT: ('Agora não deu', f'O {there} não respondeu, ou ainda não autorizou este computador. O PIN não saiu daqui.', 'warn', 'dialog-question-symbolic', (('Tentar de novo', 'main', RETRY), ('Deixar', '', FINE))),
        CHANGED: ('Não dá para confirmar', f'A identidade do {there} mudou. Não escreva o PIN; desbloqueie lá.', 'bad', 'security-low-symbolic', fine),
    }.get(latch.how)
