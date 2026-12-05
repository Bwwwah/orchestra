"""Totals of the payments of a CSV file, month by month."""

import datetime
import re
from decimal import Decimal

DATE = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}")
AMOUNT = re.compile(r"-?[0-9]+(?:\.[0-9]{1,2})?")


def monthly_totals(lines):
    """[(month, total)] for the lines of a `date,amount` CSV file, sorted by month."""
    totals = {}
    for number, line in enumerate(lines[1:], start=2):
        if not line.strip():
            continue
        fields = [field.strip() for field in line.split(",")]
        if len(fields) != 2 or not DATE.fullmatch(fields[0]) or not AMOUNT.fullmatch(fields[1]):
            raise ValueError(f"line {number}: {line.strip()!r}")
        try:
            datetime.datetime.strptime(fields[0], "%Y-%m-%d")
        except ValueError:
            raise ValueError(f"line {number}: no such day {fields[0]}") from None
        month = fields[0][:7]
        totals[month] = totals.get(month, Decimal(0)) + Decimal(fields[1])
    return [(month, f"{totals[month]:.2f}") for month in sorted(totals)]
