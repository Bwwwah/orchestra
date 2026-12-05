# 1. Fix the word counter

`count_words(text)` in `word_count.py` should return how many times each word appears in
`text`, ignoring case. It gives wrong counts: punctuation and line breaks stick to the words,
and empty strings are counted as words.

Fix it so that:

- a word is a run of letters (of any alphabet, `é` included) or digits;
- an apostrophe between two letters or digits belongs to the word (`don't` is one word);
- words are compared in lower case: `Hello` and `hello` are the same word;
- the result is a dict from each word, in lower case, to its count; a text without words
  gives `{}`.

Check with `python3 -m unittest -v` in this folder. Don't change `test_word_count.py`.
