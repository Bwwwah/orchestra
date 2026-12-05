# 4. Take items out of the inventory

`inventory.py` keeps the quantities in stock and `report.py` prints them. Add what follows
without changing what already works: the tests that pass today must still pass.

1. `Inventory.add(name, qty)` only accepts a whole number above zero as `qty` (an `int`;
   `True` and `False` don't count): anything else raises `ValueError` and changes nothing.
2. A new `Inventory.remove(name, qty)` takes `qty` items out, with the same rule for `qty`.
   - When fewer than `qty` are in stock (or none), it raises `OutOfStock`, a new exception of
     `inventory.py` that is a subclass of `ValueError`, whose message contains the item's
     name; the stock doesn't change.
   - When it takes out the last ones, the item is gone: it is no longer in `names()`.
3. A new `Inventory.low_stock(threshold)` returns the names of the items whose quantity is
   below `threshold`, sorted.
4. `report.render(inventory, low=None)` takes a new optional `low`: when it is given, the line
   of each item whose quantity is below it ends with ` (low)`. Without it, the report doesn't
   change.

Check with `python3 -m unittest -v` in this folder. Don't change `test_inventory.py`.
