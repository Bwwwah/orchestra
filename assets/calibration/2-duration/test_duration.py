import unittest

from duration import parse_duration


class ParseDuration(unittest.TestCase):
    def test_valid(self):
        cases = {
            "1h30m": 5400,
            "45s": 45,
            "2h5s": 7205,
            "90m": 5400,
            "1h0m0s": 3600,
            "0s": 0,
            "12h34m56s": 45296,
            "100s": 100,
        }
        for text, seconds in cases.items():
            with self.subTest(text=text):
                self.assertEqual(parse_duration(text), seconds)
                self.assertIs(type(parse_duration(text)), int)

    def test_surrounding_spaces(self):
        self.assertEqual(parse_duration("  10m \n"), 600)

    def test_invalid(self):
        for text in ["", "   ", "1x", "30m1h", "1h1h", "h", "1.5h", "1 h", "1h 30m",
                     "-1h", "1H", "10", "m30", "1h30", "1s1m"]:
            with self.subTest(text=text):
                with self.assertRaises(ValueError):
                    parse_duration(text)


if __name__ == "__main__":
    unittest.main()
