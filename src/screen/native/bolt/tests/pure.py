# O desbloqueio sem abrir janelas.
import unittest


def typing(left=3):
    latch = Latch()
    latch.take(bytes([MAY, 1]), 0)
    assert latch.lock(True) is None and latch.open() == bytes([OPENS])
    latch.take(bytes([CONFIRMED, left]) + b'girassol', 0)
    return latch


def press(latch, *codes, plain=True):
    said = None
    for code in codes:
        said = latch.typed(code, DOWN, plain, True, 1)[1] or said
        latch.typed(code, UP, plain, True, 1)
    return said


class Bolt(unittest.TestCase):
    def test_it_is_written_only_after_it_is_confirmed(self):
        latch = Latch()
        self.assertIsNone(latch.open())
        latch.take(bytes([MAY, 1]), 0)
        self.assertIsNone(latch.open(), 'não está bloqueado')
        latch.lock(True)
        self.assertEqual(latch.typed(3, DOWN, True, True, 0), (THEIRS, None))
        latch.open()
        self.assertEqual((press(latch, 3, 6, 9, 11, 28), bytes(latch.pin)), (None, b''))
        latch.take(bytes([CONFIRMED, 3]) + b'girassol', 0)
        self.assertEqual(press(latch, 3, 6, 9, 11, 28), bytes([TYPED]) + b'2580')
        self.assertEqual((latch.phase, latch.pin), (SENDING, b''), 'serve uma vez')

    def test_both_rows_of_digits_and_nothing_else(self):
        latch = typing()
        press(latch, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 79, 80, 81, 75, 76, 77, 71, 72, 73, 82, 30, 57)
        self.assertEqual(latch.pin, b'12345678901234567890')
        press(latch, 2, plain=False)
        press(latch, 14, 14)
        self.assertEqual(latch.pin, b'123456789012345678')
        press(latch, *[2] * 40)
        self.assertEqual(len(latch.pin), LONGEST)
        latch = typing()
        self.assertIsNone(press(latch, 2, 2, 2, 28), 'três são poucos')
        self.assertIsNone(press(latch, 2, 28, plain=False))

    def test_no_key_goes_to_the_other_computer_meanwhile(self):
        latch = typing()
        for code in 30, 29, 56, 2, 1:
            self.assertEqual(latch.typed(code, DOWN, True, True, 1)[0], OURS)
        self.assertEqual(latch.phase, SHUT)
        for code in 30, 29, 56, 2, 1:
            self.assertEqual(latch.typed(code, UP, True, True, 1)[0], OURS, 'largada depois de cancelar')
        self.assertEqual(latch.typed(30, DOWN, True, True, 2)[0], THEIRS)
        self.assertEqual(typing().typed(3, DOWN, True, False, 1)[0], THEIRS, 'tapado pela contagem')

    def test_escape_cancels_and_held_leaves(self):
        latch = typing()
        self.assertEqual(latch.typed(QUIT, DOWN, True, True, 1), (OURS, bytes([DROPS])))
        self.assertEqual([latch.typed(QUIT, HELD, True, True, at)[0] for at in (3.9, 4)], [OURS, LEAVES])

    def test_each_answer(self):
        latch = typing()
        press(latch, 2, 2, 2, 2, 28)
        latch.take(bytes([WRONG, 1]), 2)
        self.assertIn('Resta 1 tentativa', latched(latch, 'X')[1])
        press(latch, 2)
        self.assertNotIn('Não desbloqueou', latched(latch, 'X')[1])
        for how in OPENED, UNSURE, SPENT, UNLINKED, SILENT, FAR, CHANGED:
            latch = typing()
            press(latch, 2, 2, 2, 2)
            latch.take(bytes([how]), 2)
            self.assertEqual((latch.phase, latch.how, latch.pin), (ENDED, how, b''))
            self.assertTrue(how == OPENED or latched(latch, 'X'))
            self.assertIsNone(latch.leave())

    def test_it_is_wiped_when_left_alone_or_unlocked_there(self):
        latch = typing()
        press(latch, 2, 2, 2, 2)
        kept = latch.pin
        self.assertIsNone(latch.idle(60))
        self.assertEqual((latch.idle(61), kept, latch.phase), (bytes([DROPS]), b'', SHUT))
        self.assertEqual((typing().lock(False), latched(latch, 'X')[0]), (bytes([DROPS]), 'Está bloqueado'))
        latch = typing()
        press(latch, 2, 2, 2, 2, 28)
        self.assertIsNone(latch.lock(False))
        self.assertEqual(latched(latch, 'X')[0], 'A desbloquear…', 'ainda se espera pelo resultado')

    def test_what_is_out_of_place_changes_nothing(self):
        for data in b'', bytes([CONFIRMED]), bytes([CONFIRMED, 3]), bytes([WRONG]), bytes([WRONG, 2]), bytes([OPENED, 1]), bytes([99]):
            latch = typing()
            press(latch, 2)
            latch.take(data, 1)
            self.assertEqual((latch.phase, latch.pin), (TYPING, b'1'))


unittest.main(argv=['fecho'])
