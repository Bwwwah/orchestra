# 5. Put tasks in order

Write `order(tasks)` in `order.py`. `tasks` is a dict from each task's name to the list of the
names of the tasks it depends on: `{"deploy": ["build", "test"], "test": ["build"], "build": []}`.

Return the list of all the task names, each after every task it depends on. When several
tasks could come next, the one whose name comes first in alphabetical order (plain string
comparison) goes first, so that there is only one right answer. The example gives
`["build", "test", "deploy"]`.

Errors, both defined in `order.py`:

- A dependency that isn't a key of `tasks` raises `UnknownTask`, a subclass of `ValueError`,
  whose `name` attribute is that dependency's name.
- When tasks depend on each other in a circle, `order` raises `CycleError`, a subclass of
  `ValueError`, whose `cycle` attribute is the list of the names around one such circle: each
  depends on the next, and the last on the first. The list starts with the name that comes
  first in alphabetical order among them. `{"a": ["b"], "b": ["a"]}` gives `["a", "b"]`, and
  a task that depends on itself gives `[its name]`. When there are several circles, any one of
  them will do.

It must also work on long chains of tasks (tens of thousands, each depending on the one
before), in well under a second.

Check with `python3 -m unittest -v` in this folder. Don't change `test_order.py`.
