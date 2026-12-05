"""A printable report of an inventory."""


def render(inventory, low=None):
    """One line per item in stock: `name: quantity`, followed by ` (low)` when the quantity
    is below `low`."""
    lines = []
    for name in inventory.names():
        line = f"{name}: {inventory.quantity(name)}"
        if low is not None and inventory.quantity(name) < low:
            line += " (low)"
        lines.append(line)
    return "\n".join(lines)
