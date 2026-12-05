"""Counting the words of a text."""

import re

WORD = re.compile(r"[^\W_]+(?:'[^\W_]+)*")


def count_words(text):
    """How many times each word appears in `text`, ignoring case."""
    counts = {}
    for word in WORD.findall(text):
        word = word.lower()
        counts[word] = counts.get(word, 0) + 1
    return counts
