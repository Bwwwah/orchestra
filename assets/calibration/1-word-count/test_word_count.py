import unittest

from word_count import count_words


class CountWords(unittest.TestCase):
    def test_punctuation_is_not_part_of_words(self):
        self.assertEqual(count_words("Hello, world! hello"), {"hello": 2, "world": 1})

    def test_line_breaks_and_repeated_spaces(self):
        self.assertEqual(count_words("one\ntwo  two\tthree"), {"one": 1, "two": 2, "three": 1})

    def test_no_words(self):
        self.assertEqual(count_words(""), {})
        self.assertEqual(count_words("  ... -- !  "), {})

    def test_apostrophe_inside_a_word(self):
        self.assertEqual(count_words("Don't stop, don't."), {"don't": 2, "stop": 1})

    def test_quotes_around_a_word(self):
        self.assertEqual(count_words("'yes' he said"), {"yes": 1, "he": 1, "said": 1})

    def test_accented_letters(self):
        self.assertEqual(count_words("Été, été. Café"), {"été": 2, "café": 1})

    def test_digits(self):
        self.assertEqual(count_words("a1 A1 42"), {"a1": 2, "42": 1})


if __name__ == "__main__":
    unittest.main()
