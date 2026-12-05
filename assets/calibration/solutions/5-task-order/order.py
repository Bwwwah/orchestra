"""Putting tasks in the order their dependencies need."""

import heapq


class UnknownTask(ValueError):
    """A dependency that isn't one of the tasks."""

    def __init__(self, name):
        super().__init__(f"unknown task: {name}")
        self.name = name


class CycleError(ValueError):
    """Tasks that depend on each other in a circle."""

    def __init__(self, cycle):
        super().__init__("tasks in a circle: " + " -> ".join(cycle))
        self.cycle = cycle


def order(tasks):
    """The names of `tasks` (name -> names it depends on), each after its dependencies."""
    deps = {name: set(needs) for name, needs in tasks.items()}
    dependents = {name: [] for name in deps}
    for name, needs in deps.items():
        for need in needs:
            if need not in deps:
                raise UnknownTask(need)
            dependents[need].append(name)
    waiting = {name: len(needs) for name, needs in deps.items()}
    ready = [name for name, n in waiting.items() if n == 0]
    heapq.heapify(ready)
    result = []
    while ready:
        name = heapq.heappop(ready)
        result.append(name)
        for other in dependents[name]:
            waiting[other] -= 1
            if waiting[other] == 0:
                heapq.heappush(ready, other)
    if len(result) == len(deps):
        return result
    # Every task left waits for another task left: following them comes back round.
    left = {name for name, n in waiting.items() if n > 0}
    seen = {}
    path = []
    name = min(left)
    while name not in seen:
        seen[name] = len(path)
        path.append(name)
        name = min(need for need in deps[name] if need in left)
    cycle = path[seen[name]:]
    first = cycle.index(min(cycle))
    raise CycleError(cycle[first:] + cycle[:first])
