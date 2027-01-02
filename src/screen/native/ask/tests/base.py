# Um pedido de UAC sem abrir janelas: os casos da janela do Windows (`screen/win/show/notes/ask/tests`), um por um.
import struct, unittest

SIZE = 456, 376


def picture(number, size=SIZE, age=0, rows=()):
    pixels = bytearray(b'\xf3' * (size[0] * size[1] * 3))
    for row in rows:
        pixels[row * size[0] * 3:row * size[0] * 3 + 30] = b'\x09' * 30
    word = 'maçã'.encode()
    return bytes([PICTURE]) + struct.pack('>IBHHB', number, age, *size, len(word)) + word + bytes(pixels)


def armed():
    ask = Ask()
    ask.take(picture(7), 0)
    assert ask.paint(1, 0) and ask.shown() == struct.pack('>BI', SHOWN, 7) and ask.arm() == struct.pack('>BI', ARM, 7)
    ask.armed()
    return ask


def click(ask, id, point, now):
    ask.touch(id, point, now)
    return ask.click(id, point, now)


def hit(number, x, y):
    return struct.pack('>BIHH', CLICK, number, x, y)


def key(ask, key, now, plain=True, until=.05):
    ask.typed(key, DOWN, plain, True, now)
    return ask.typed(key, UP, plain, True, now + until)[1]


