"""Computing arithmetic expressions exactly."""

from fractions import Fraction


class ExprError(ValueError):
    """An expression that can't be computed, and where."""

    def __init__(self, message, position):
        super().__init__(f"{message} at {position}")
        self.position = position


class _Parser:
    def __init__(self, text):
        self.text = text
        self.at = 0

    def peek(self):
        while self.at < len(self.text) and self.text[self.at] == " ":
            self.at += 1
        return self.text[self.at] if self.at < len(self.text) else ""

    def fail(self):
        raise ExprError("unexpected " + (repr(self.peek()) if self.peek() else "end"), self.at)

    def whole(self):
        value = self.sum()
        if self.peek():
            self.fail()
        return value

    def sum(self):
        value = self.product()
        while self.peek() in ("+", "-"):
            sign = self.peek()
            self.at += 1
            other = self.product()
            value = value + other if sign == "+" else value - other
        return value

    def product(self):
        value = self.signed()
        while self.peek() in ("*", "/"):
            op, where = self.peek(), self.at
            self.at += 1
            other = self.signed()
            if op == "*":
                value *= other
            elif other == 0:
                raise ExprError("division by zero", where)
            else:
                value /= other
        return value

    def signed(self):
        if self.peek() in ("+", "-"):
            sign = self.peek()
            self.at += 1
            value = self.signed()
            return -value if sign == "-" else value
        return self.power()

    def power(self):
        value = self.atom()
        if self.peek() == "^":
            where = self.at
            self.at += 1
            exponent = self.signed()
            if exponent.denominator != 1:
                raise ExprError("exponent not whole", where)
            if value == 0 and exponent < 0:
                raise ExprError("division by zero", where)
            value = value ** int(exponent)
        return value

    def atom(self):
        c = self.peek()
        if c == "(":
            self.at += 1
            value = self.sum()
            if self.peek() != ")":
                self.fail()
            self.at += 1
            return value
        start = self.at
        while self.at < len(self.text) and self.text[self.at] in "0123456789":
            self.at += 1
        if self.at == start:
            self.fail()
        return Fraction(int(self.text[start:self.at]))


def evaluate(text):
    """The exact value of the expression in `text`, as a Fraction."""
    return _Parser(text).whole()
