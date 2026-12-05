"""Counting the words of a text."""


def count_words(text):
    """How many times each word appears in `text`, ignoring case."""
    counts = {}
    for word in text.split(" "):
        word = word.lower()
        counts[word] = counts.get(word, 0) + 1
    return counts
