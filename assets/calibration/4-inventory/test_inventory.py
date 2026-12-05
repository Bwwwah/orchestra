import unittest

from inventory import Inventory
from report import render


def stocked():
    inv = Inventory()
    inv.add("pear", 5)
    inv.add("apple", 2)
    inv.add("pear", 1)
    return inv


class WhatAlreadyWorks(unittest.TestCase):
    def test_add_and_quantity(self):
        inv = stocked()
        self.assertEqual(inv.quantity("pear"), 6)
        self.assertEqual(inv.quantity("apple"), 2)
        self.assertEqual(inv.quantity("plum"), 0)

    def test_names_sorted(self):
        self.assertEqual(stocked().names(), ["apple", "pear"])

    def test_report(self):
        self.assertEqual(render(stocked()), "apple: 2\npear: 6")
        self.assertEqual(render(Inventory()), "")


class Quantities(unittest.TestCase):
    def test_add_rejects_bad_quantities(self):
        inv = stocked()
        for qty in [0, -1, 1.5, "3", None, True]:
            with self.subTest(qty=qty):
                with self.assertRaises(ValueError):
                    inv.add("pear", qty)
        self.assertEqual(inv.quantity("pear"), 6)
        self.assertEqual(inv.names(), ["apple", "pear"])

    def test_remove_rejects_bad_quantities(self):
        inv = stocked()
        for qty in [0, -2, 2.0, "1", False]:
            with self.subTest(qty=qty):
                with self.assertRaises(ValueError):
                    inv.remove("pear", qty)
        self.assertEqual(inv.quantity("pear"), 6)


class Remove(unittest.TestCase):
    def test_remove_some(self):
        inv = stocked()
        inv.remove("pear", 4)
        self.assertEqual(inv.quantity("pear"), 2)

    def test_remove_all(self):
        inv = stocked()
        inv.remove("apple", 2)
        self.assertEqual(inv.quantity("apple"), 0)
        self.assertEqual(inv.names(), ["pear"])
        self.assertEqual(render(inv), "pear: 6")

    def test_not_enough(self):
        from inventory import OutOfStock

        self.assertTrue(issubclass(OutOfStock, ValueError))
        inv = stocked()
        with self.assertRaisesRegex(OutOfStock, "apple"):
            inv.remove("apple", 3)
        self.assertEqual(inv.quantity("apple"), 2)
        with self.assertRaisesRegex(OutOfStock, "plum"):
            inv.remove("plum", 1)
        self.assertEqual(inv.names(), ["apple", "pear"])


class LowStock(unittest.TestCase):
    def test_low_stock(self):
        inv = stocked()
        inv.add("fig", 1)
        self.assertEqual(inv.low_stock(3), ["apple", "fig"])
        self.assertEqual(inv.low_stock(2), ["fig"])
        self.assertEqual(inv.low_stock(1), [])
        self.assertEqual(Inventory().low_stock(10), [])

    def test_report_marks_low_items(self):
        inv = stocked()
        self.assertEqual(render(inv, low=3), "apple: 2 (low)\npear: 6")
        self.assertEqual(render(inv, low=7), "apple: 2 (low)\npear: 6 (low)")
        self.assertEqual(render(inv, low=2), "apple: 2\npear: 6")


if __name__ == "__main__":
    unittest.main()
