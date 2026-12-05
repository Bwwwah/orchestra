"""The quantities of items in stock."""


class OutOfStock(ValueError):
    """Fewer items in stock than asked for."""


def _check(qty):
    if type(qty) is not int or qty <= 0:
        raise ValueError(f"not a quantity: {qty!r}")


class Inventory:
    """Quantities in stock, by item name."""

    def __init__(self):
        self._items = {}

    def add(self, name, qty):
        """Put `qty` more items called `name` in stock."""
        _check(qty)
        self._items[name] = self._items.get(name, 0) + qty

    def remove(self, name, qty):
        """Take `qty` items called `name` out of stock."""
        _check(qty)
        have = self._items.get(name, 0)
        if have < qty:
            raise OutOfStock(f"{name}: {have} in stock, {qty} asked for")
        if have == qty:
            del self._items[name]
        else:
            self._items[name] = have - qty

    def quantity(self, name):
        """How many items called `name` are in stock."""
        return self._items.get(name, 0)

    def names(self):
        """The names of the items in stock, sorted."""
        return sorted(self._items)

    def low_stock(self, threshold):
        """The names of the items with fewer than `threshold` in stock, sorted."""
        return [name for name in self.names() if self._items[name] < threshold]
