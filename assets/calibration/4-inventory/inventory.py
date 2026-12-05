"""The quantities of items in stock."""


class Inventory:
    """Quantities in stock, by item name."""

    def __init__(self):
        self._items = {}

    def add(self, name, qty):
        """Put `qty` more items called `name` in stock."""
        self._items[name] = self._items.get(name, 0) + qty

    def quantity(self, name):
        """How many items called `name` are in stock."""
        return self._items.get(name, 0)

    def names(self):
        """The names of the items in stock, sorted."""
        return sorted(self._items)
