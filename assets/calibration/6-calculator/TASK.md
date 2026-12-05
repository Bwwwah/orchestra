# 6. Compute an expression

Write `evaluate(text)` in `calc.py`. It computes an arithmetic expression and returns its
exact value as a `fractions.Fraction`.

The expression is made of:

- numbers: the digits 0 to 9 only (no point, no sign of their own);
- `+`, `-`, `*`, `/` (exact division: `7/2` is `Fraction(7, 2)`) and `^` (power);
- `+` and `-` in front of a value (`-3`, `--3`, `2*-3`);
- parentheses;
- spaces anywhere between the parts.

The rules are the usual ones: `^` comes first, then `*` and `/`, then `+` and `-`. `+`, `-`,
`*` and `/` group from the left (`8-3-2` is 3, `8/4/2` is 1); `^` groups from the right
(`2^3^2` is 512). A sign in front of a value comes after `^`, so `-2^2` is -4, but it may start
the exponent: `2^-1` is 1/2. The exponent must have a whole value.

Errors raise `ExprError`, a subclass of `ValueError` defined in `calc.py`, whose `position`
attribute is an index in `text`:

- for a mistake in the writing, the position of the first character where the expression
  can't go on (`len(text)` when it ends too soon): `"1 + * 2"` gives 4, `"(1+2"` gives 4,
  `"2 $ 3"` gives 2, `"12 34"` gives 3, `""` gives 0;
- for a division by zero, the position of its `/` (or of the `^` for `0^-1`);
- for an exponent that isn't whole, the position of its `^`.

Don't use `eval` or anything else that runs the text as Python.

Check with `python3 -m unittest -v` in this folder. Don't change `test_calc.py`.
