"""A printable report of an inventory."""


def render(inventory):
    """One line per item in stock: `name: quantity`."""
    lines = []
    for name in inventory.names():
        lines.append(f"{name}: {inventory.quantity(name)}")
    return "\n".join(lines)
