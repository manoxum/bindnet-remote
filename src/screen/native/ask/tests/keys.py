# De quem é cada tecla, e o que se diz quando corre mal.
class Keys(unittest.TestCase):
    def test_keys_answer_only_when_pressed_and_let_go_here(self):
        ask = armed()
        self.assertEqual(ask.typed(ENTER, UP, True, True, 1), (THEIRS, None))
        self.assertEqual(key(ask, ENTER, 1.2), struct.pack('>BIB', PRESS, 7, ENTER))
        for down, up in (False, True), (True, False):
            ask = armed()
            self.assertEqual(ask.typed(ESCAPE, DOWN, down, True, 1), (OURS, None))
            self.assertEqual(ask.typed(ESCAPE, UP, up, True, 1.1), (OURS, None))
        self.assertIsNone(key(armed(), ENTER, .69, until=.1), 'cedo demais, mesmo largada tarde')
        ask = armed()
        ask.typed(ESCAPE, DOWN, True, True, 2)
        self.assertEqual([ask.typed(ESCAPE, HELD, True, True, at)[0] for at in (4.9, 5)], [OURS, LEAVES])
        self.assertIsNone(ask.typed(ESCAPE, UP, True, True, 5.1)[1])

    def test_whose_each_key_is(self):
        ask = armed()
        self.assertEqual(ask.typed(ENTER, DOWN, True, False, 1)[0], THEIRS, 'tapado pela contagem')
        self.assertEqual(ask.typed(ENTER, HELD, True, True, 1.1)[0], THEIRS)
        for end in GONE, UNKNOWN, IDENTITY:
            ask = armed()
            ask.typed(ENTER, DOWN, True, True, 1)
            ask.take(bytes([end]), 1.1)
            self.assertEqual(ask.typed(ENTER, HELD, True, True, 1.2), (OURS, None))
            ask.take(picture(8), 1.2)
            self.assertEqual(ask.typed(ENTER, UP, True, True, 1.3), (OURS, None), 'nem responde ao seguinte')
            self.assertEqual(ask.typed(ENTER, DOWN, True, True, 2)[0], THEIRS)

    def test_a_key_still_down_from_before_is_not_an_answer(self):
        ask = armed()
        ask.let_go()
        ask.returned = 5
        self.assertIsNone(key(ask, ENTER, 5.03) or key(ask, ESCAPE, 5.1))
        self.assertTrue(click(ask, 1, (5, 5), 5.2), 'o rato não fica premido de antes')
        self.assertTrue(key(ask, ENTER, 5.95))

    def test_with_someone_there_only_escape_answers(self):
        ask = armed()
        ask.touch(1, (5, 5), 3)
        ask.typed(ENTER, DOWN, True, True, 3)
        ask.take(bytes([LOCAL]), 3.01)
        self.assertIsNone(ask.click(1, (5, 5), 3.02) or ask.typed(ENTER, UP, True, True, 3.02)[1] or click(ask, 1, (5, 5), 3.1))
        self.assertEqual(told(ask, 'X', 3)[0], 'Responda no outro computador')
        self.assertEqual(key(ask, ESCAPE, 3.2), struct.pack('>BIB', PRESS, 7, ESCAPE))
        ask.take(bytes([GONE]), 3.3)
        ask.take(bytes([LOCAL]), 3.3)
        ask.take(picture(8), 3.4)
        self.assertEqual(told(ask, 'X', 3.4)[0], 'Permitir este pedido?')

    def test_each_failure_says_what_happened_and_until_when(self):
        for end, act, stays in (IDENTITY, THERE_NOW, False), (UNKNOWN, UNDERSTOOD, True):
            for leave in Ask.nothing_there, lambda ask: ask.expire(120):
                ask = armed()
                ask.take(bytes([end]), 0)
                ask.take(bytes([GONE]), 0)
                ask.expire(119)
                self.assertEqual([one[2] for one in told(ask, 'X', 0)[5]], [act])
                self.assertIsNone(ask.arm())
                leave(ask)
                self.assertEqual(ask.busy(), stays)

    def test_each_prompt_has_its_own_time(self):
        ask = armed()
        ask.take(bytes([UNKNOWN]), 0)
        for number, age, now, part in (8, 0, 110, 1), (9, 0, 140, .75):
            ask.take(picture(number, age=age), now)
            self.assertEqual(told(ask, 'X', now)[4], part)
        ask = Ask()
        ask.take(picture(1, age=90), 0)
        self.assertEqual(told(ask, 'X', 0)[4], .25)

    def test_a_broken_message_changes_nothing(self):
        whole = picture(1, (2, 1))
        for data in [whole[:cut] for cut in range(len(whole))] + [whole + b'\0', b'\x09', bytes([GONE, 1])]:
            ask = Ask()
            ask.take(data, 0)
            self.assertFalse(ask.busy())


unittest.main(argv=['pedido'])
