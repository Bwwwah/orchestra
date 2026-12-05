# 2. Read a duration

Write `parse_duration(text)` in `duration.py`. It reads a duration such as `1h30m` and
returns it in seconds, as an `int`.

- A duration is one or more parts `<number><unit>`, written without spaces. The number is
  made of the digits 0 to 9; the unit is `h` (hours), `m` (minutes) or `s` (seconds), in
  lower case.
- The parts come in that order (hours, then minutes, then seconds), each at most once, and
  any of them may be left out: `45s`, `2h5s` and `90m` are valid (minutes and seconds may go
  past 59).
- Spaces before and after the whole duration are ignored.
- Anything else raises `ValueError`: an empty text, an unknown unit, parts out of order or
  repeated, a unit without a number, a decimal or negative number, a space inside.

Check with `python3 -m unittest -v` in this folder. Don't change `test_duration.py`.
