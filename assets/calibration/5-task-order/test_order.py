import time
import unittest

import order as module
from order import order


def around(cycle, tasks):
    """Whether each name of `cycle` depends on the next, and the last on the first."""
    return all(cycle[(i + 1) % len(cycle)] in tasks[name] for i, name in enumerate(cycle))


class Order(unittest.TestCase):
    def test_example(self):
        tasks = {"deploy": ["build", "test"], "test": ["build"], "build": []}
        self.assertEqual(order(tasks), ["build", "test", "deploy"])

    def test_alphabetical_among_ready_tasks(self):
        tasks = {"c": [], "b": [], "a": ["c"], "d": ["b"]}
        self.assertEqual(order(tasks), ["b", "c", "a", "d"])
        tasks = {"z": [], "y": ["z"], "x": ["z"], "a": ["y"]}
        self.assertEqual(order(tasks), ["z", "x", "y", "a"])

    def test_empty_and_repeated_dependencies(self):
        self.assertEqual(order({}), [])
        self.assertEqual(order({"b": ["a", "a"], "a": []}), ["a", "b"])

    def test_unknown_dependency(self):
        self.assertTrue(issubclass(module.UnknownTask, ValueError))
        with self.assertRaises(module.UnknownTask) as caught:
            order({"a": [], "b": ["a", "ghost"]})
        self.assertEqual(caught.exception.name, "ghost")

    def test_two_tasks_in_a_circle(self):
        self.assertTrue(issubclass(module.CycleError, ValueError))
        with self.assertRaises(module.CycleError) as caught:
            order({"b": ["a"], "a": ["b"]})
        self.assertEqual(caught.exception.cycle, ["a", "b"])

    def test_depends_on_itself(self):
        with self.assertRaises(module.CycleError) as caught:
            order({"a": [], "self": ["a", "self"]})
        self.assertEqual(caught.exception.cycle, ["self"])

    def test_circle_with_other_tasks_around(self):
        tasks = {"start": [], "m": ["start", "q"], "q": ["k"], "k": ["m"], "end": ["k"]}
        with self.assertRaises(module.CycleError) as caught:
            order(tasks)
        self.assertEqual(caught.exception.cycle, ["k", "m", "q"])

    def test_several_circles(self):
        tasks = {"a": ["b"], "b": ["a"], "c": ["d"], "d": ["e"], "e": ["c"], "f": ["a", "c"]}
        with self.assertRaises(module.CycleError) as caught:
            order(tasks)
        cycle = caught.exception.cycle
        self.assertIn(sorted(cycle), [["a", "b"], ["c", "d", "e"]])
        self.assertEqual(cycle[0], min(cycle))
        self.assertTrue(around(cycle, tasks))

    def test_long_chain(self):
        n = 50000
        tasks = {f"t{i:05}": [f"t{i - 1:05}"] if i else [] for i in range(n)}
        started = time.perf_counter()
        result = order(tasks)
        self.assertLess(time.perf_counter() - started, 5)
        self.assertEqual(result, [f"t{i:05}" for i in range(n)])

    def test_long_circle(self):
        n = 50000
        tasks = {f"t{i:05}": [f"t{(i + 1) % n:05}"] for i in range(n)}
        with self.assertRaises(module.CycleError) as caught:
            order(tasks)
        self.assertEqual(caught.exception.cycle, [f"t{i:05}" for i in range(n)])


if __name__ == "__main__":
    unittest.main()
