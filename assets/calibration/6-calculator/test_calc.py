import unittest
from fractions import Fraction

import calc
from calc import evaluate


class Values(unittest.TestCase):
    def check(self, cases):
        for text, value in cases.items():
            with self.subTest(text=text):
                result = evaluate(text)
                self.assertIsInstance(result, Fraction)
                self.assertEqual(result, value)

    def test_numbers_and_spaces(self):
        self.check({"42": 42, "  7 ": 7, "007": 7, "1 + 2": 3, "12+30": 42})

    def test_precedence(self):
        self.check({"2+3*4": 14, "(2+3)*4": 20, "2*3+4": 10, "10-2*3": 4, "2*3^2": 18})

    def test_grouping(self):
        self.check({"8-3-2": 3, "8/4/2": 1, "2^3^2": 512, "(2^3)^2": 64, "2-(3-4)": 3})

    def test_exact_division(self):
        self.check({"7/2": Fraction(7, 2), "1/3+1/6": Fraction(1, 2), "(1/3)*3": 1})

    def test_signs(self):
        self.check({"-3": -3, "--3": 3, "+3": 3, "2*-3": -6, "-2^2": -4, "(-2)^2": 4,
                    "2^-1": Fraction(1, 2), "-(1+2)": -3, "1 - -1": 2})

    def test_powers(self):
        self.check({"2^10": 1024, "(1/2)^2": Fraction(1, 4), "4^(6/3)": 16, "5^0": 1,
                    "(2/3)^-2": Fraction(9, 4)})


class Errors(unittest.TestCase):
    def position(self, text):
        with self.assertRaises(calc.ExprError) as caught:
            evaluate(text)
        return caught.exception.position

    def test_is_a_value_error(self):
        self.assertTrue(issubclass(calc.ExprError, ValueError))

    def test_writing_mistakes(self):
        cases = {
            "1 + * 2": 4,
            "(1+2": 4,
            "2 $ 3": 2,
            "12 34": 3,
            "": 0,
            "   ": 3,
            "1 +": 3,
            "1+2)": 3,
            "()": 1,
            "1.5": 1,
            "2*(3+)": 5,
            "x": 0,
            "2^": 2,
            "__import__('os')": 0,
        }
        for text, position in cases.items():
            with self.subTest(text=text):
                self.assertEqual(self.position(text), position)

    def test_division_by_zero(self):
        self.assertEqual(self.position("1/0"), 1)
        self.assertEqual(self.position("3 + 1/(2-2)"), 5)
        self.assertEqual(self.position("2 * 0^-1"), 5)

    def test_exponent_not_whole(self):
        self.assertEqual(self.position("4^(1/2)"), 1)
        self.assertEqual(self.position("1 + 2^3^(1/2)"), 7)


if __name__ == "__main__":
    unittest.main()
