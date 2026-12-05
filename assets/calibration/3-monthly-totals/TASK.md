# 3. Total the spending of each month

Write `monthly_totals(lines)` in `totals.py`. `lines` is a list of lines read from a CSV
file of payments:

```
date,amount
2024-01-05,10.10
2024-01-20,5.6
2024-02-01,-3
```

- The first line is always the header `date,amount`: skip it.
- Each other line is `date,amount`. The date is written `YYYY-MM-DD` and must be a real day
  of the calendar. The amount is an optional `-`, digits, then optionally a point and one or
  two digits (`7`, `12.5`, `-3.20`). Spaces around a field and around the line are allowed.
- Lines that are empty or only spaces are skipped.
- Any other line raises `ValueError` whose message contains `line N`, N being its number in
  `lines`, counting from 1 with the header.

Return a list of `(month, total)` tuples, one per month that has payments, sorted by month:
`month` is written `YYYY-MM`, and `total` is a string with exactly two decimals (`"15.70"`,
`"-3.00"`). The sums must be exact: `0.1` and `0.2` make `"0.30"`.

For the lines above: `[("2024-01", "15.70"), ("2024-02", "-3.00")]`.

Check with `python3 -m unittest -v` in this folder. Don't change `test_totals.py`.
