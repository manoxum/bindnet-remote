# O que conta como resposta, e quando.
class Count(unittest.TestCase):
    def test_nothing_counts_until_it_is_seen_and_armed(self):
        ask = Ask()
        ask.take(picture(7), 0)
        self.assertIsNone(ask.arm())
        self.assertFalse(ask.paint(2, 0))
        self.assertEqual((ask.paint(1, 0), ask.paint(1, 0)), (True, False))
        self.assertEqual((ask.shown(), ask.shown()), (struct.pack('>BI', SHOWN, 7), None))
        self.assertIsNone(click(ask, 1, (5, 5), 5))
        self.assertIsNotNone(ask.arm())
        self.assertIsNone(ask.arm() or click(ask, 1, (5, 5), 5))
        ask.armed()
        self.assertEqual(click(ask, 1, (5, 6), 5), hit(7, 5, 6))
        self.assertIsNone(click(ask, 1, (5, 6), 5.2), 'um duplo clique responde uma vez')

    def test_the_end_takes_everything_and_the_next_starts_over(self):
        for end in GONE, IDENTITY, UNKNOWN:
            ask = armed()
            ask.take(bytes([end]), 0)
            self.assertFalse(ask.shot or ask.holds_keys() or click(ask, 1, (5, 5), 9))
            ask.take(picture(1), 0)
            self.assertEqual(told(ask, 'X', 0)[0], 'Permitir este pedido?')
            self.assertIsNone(click(ask, 1, (5, 5), 9))
            self.assertTrue(ask.paint(2, 0) and not ask.holds_keys())

    def test_what_is_near_the_click_or_above_it_has_to_settle(self):
        ask = armed()
        ask.take(picture(8, rows=[0]), 1)
        self.assertIsNone(click(ask, 1, (5, 5), 2) or click(ask, 2, (5, 5), 2))
        self.assertTrue(ask.paint(2, 2))
        self.assertIsNone(click(ask, 2, (70, 70), 2.6) or click(ask, 2, (400, 300), 2.6))
        self.assertIn('a mudar', told(ask, 'X', 0)[1])
        self.assertEqual(click(ask, 2, (400, 300), 2.71), hit(8, 400, 300))
        ask.take(picture(9, rows=[0, 370]), 4)
        self.assertTrue(ask.paint(3, 4))
        self.assertIsNone(key(ask, ENTER, 4.1))
        self.assertEqual(click(ask, 3, (400, 200), 4.2), hit(9, 400, 200))

    def test_another_size_waits_all_over_from_when_it_is_seen(self):
        ask = armed()
        ask.take(picture(9, (456, 500)), 3)
        ask.armed()
        self.assertTrue(ask.phase == ARMING and not ask.restarts() and ask.paint(2, 3.1))
        self.assertEqual((ask.restarts(), ask.restarts(), ask.phase), (True, False, ARMING))
        ask.armed()
        self.assertTrue(ask.holds_keys())

    def test_pictures_that_keep_coming_do_not_stop_the_wait(self):
        ask = Ask()
        ask.take(picture(1), 0)
        self.assertTrue(ask.paint(1, 0) and ask.arm())
        ask.take(picture(2, rows=[0]), 1.2)
        ask.armed()
        self.assertFalse(ask.holds_keys())
        self.assertTrue(ask.paint(2, 1.25) and ask.holds_keys())

    def test_what_was_covered_has_to_be_asked_for_again(self):
        ask = armed()
        ask.touch(1, (5, 5), 1)
        ask.typed(ENTER, DOWN, True, True, 1)
        ask.hidden()
        self.assertFalse(ask.holds_keys() or ask.arm() or ask.click(1, (5, 5), 1.1) or ask.typed(ENTER, UP, True, True, 1.1)[1])
        self.assertTrue(ask.paint(1, 2) and ask.shown() is None and ask.arm())

    def test_a_slow_link_waits_longer_each_time_up_to_a_limit(self):
        ask = armed()
        ask.take(bytes([AGAIN]), 1)
        self.assertIsNone(click(ask, 1, (5, 5), 2.09))
        self.assertEqual(click(ask, 1, (5, 5), 2.11), hit(7, 5, 5))
        for _ in range(9):
            ask.take(bytes([AGAIN]), 3)
        self.assertEqual(click(ask, 1, (5, 5), 4.91), hit(7, 5, 5))

    def test_the_extra_wait_comes_down_when_an_answer_counts(self):
        for answered, wait in (True, .7), (False, 1.1):
            ask = armed()
            ask.take(bytes([AGAIN]), 1)
            if answered:
                self.assertTrue(click(ask, 1, (5, 5), 3))
            ask.take(bytes([GONE]), 3.1)
            ask.take(picture(8), 4)
            self.assertTrue(ask.paint(2, 4) and ask.arm())
            ask.armed()
            self.assertIsNone(click(ask, 2, (5, 5), 4 + wait - .01))
            self.assertTrue(click(ask, 2, (5, 5), 4 + wait + .01))

    def test_what_cannot_be_read_cannot_be_answered(self):
        fits = lambda size, screen, scale=1: reduced(size, screen, scale) >= LEGIBLE
        self.assertTrue(fits(SIZE, (1920, 1080)) and fits((684, 564), (1920, 1080)) and fits(SIZE, (1366, 768)))
        self.assertFalse(fits((912, 1400), (1920, 1080)) or fits((912, 752), (1920, 1080)))
        ask = armed()
        ask.fits(False)
        self.assertEqual([act[2] for act in told(ask, 'X', 0)[5]], [THERE_NOW])
        self.assertFalse(ask.holds_keys() or ask.paint(1, 0) or ask.arm())
        ask.fits(True)
        self.assertTrue(ask.paint(1, 0) and ask.arm())


