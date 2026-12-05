import unittest

from totals import monthly_totals

HEADER = "date,amount"


class MonthlyTotals(unittest.TestCase):
    def test_example(self):
        lines = [HEADER, "2024-01-05,10.10", "2024-01-20,5.6", "2024-02-01,-3"]
        self.assertEqual(monthly_totals(lines), [("2024-01", "15.70"), ("2024-02", "-3.00")])

    def test_exact_sums(self):
        lines = [HEADER, "2024-03-01,0.1", "2024-03-02,0.2"]
        self.assertEqual(monthly_totals(lines), [("2024-03", "0.30")])
        many = [HEADER] + ["2024-03-01,0.01"] * 1000
        self.assertEqual(monthly_totals(many), [("2024-03", "10.00")])

    def test_sorted_by_month(self):
        lines = [HEADER, "2025-01-01,1", "2024-12-31,2", "2024-02-29,3", "2025-01-15,4"]
        self.assertEqual(
            monthly_totals(lines),
            [("2024-02", "3.00"), ("2024-12", "2.00"), ("2025-01", "5.00")],
        )

    def test_small_negative_total(self):
        lines = [HEADER, "2024-05-01,1.20", "2024-05-02,-1.5"]
        self.assertEqual(monthly_totals(lines), [("2024-05", "-0.30")])

    def test_spaces_and_blank_lines(self):
        lines = [HEADER, "", "  2024-06-01 , 4.5 ", "   ", "2024-06-02,0.50\n"]
        self.assertEqual(monthly_totals(lines), [("2024-06", "5.00")])

    def test_header_only(self):
        self.assertEqual(monthly_totals([HEADER]), [])

    def test_bad_lines(self):
        for bad in ["2024-01-05;10", "2024-01-05,abc", "2024-01-05,1.234", "2024-1-5,3",
                    "2024-13-01,1", "2023-02-29,1", "2024-01-05", "2024-01-05,1,2",
                    "2024-01-05,", ",4", "2024-01-05,1.", "2024-01-05,.5", "2024-01-05,+1"]:
            with self.subTest(line=bad):
                lines = [HEADER, "2024-01-01,1", "", bad]
                with self.assertRaisesRegex(ValueError, r"\bline 4\b"):
                    monthly_totals(lines)


if __name__ == "__main__":
    unittest.main()
