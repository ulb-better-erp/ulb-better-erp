"""Decorators of the pipeline format ulb-pipeline/1 for an IDE.

A pipeline file imports them, so an IDE completes and checks it; the
platform itself never runs a pipeline file but reads it statically
(okf/architecture/bi-pipelines.md). ``load(path)`` runs one file with
these decorators and returns the same JSON the platform's parser gives,
which CI compares for every curated pipeline.
"""

import inspect
import runpy
import textwrap

FORMAT = "ulb-pipeline/1"

_spec = None


def _current():
    if _spec is None:
        raise RuntimeError(
            "call pipeline(...) first, or load the file with ulb_pipelines.load"
        )
    return _spec


def pipeline(*, key, title, schedule=None):
    """Declares the pipeline; one call per file, after the import."""
    spec = _current()
    spec.update(key=key, title=title, schedule=schedule)


def _node(function, kind):
    node = {
        "name": function.__name__,
        "doc": inspect.getdoc(function) or "",
        "inputs": list(inspect.signature(function).parameters),
    }
    node.update(kind)
    _current()["nodes"].append(node)
    return function


def source(*, api, services):
    """A bronze node that loads one endpoint of the platform's REST API."""
    return lambda function: _node(
        function, {"kind": "source", "api": api, "services": list(services)}
    )


def sql(*, layer):
    """A silver or gold node: the function returns one SELECT naming its inputs as {input}."""

    def decorate(function):
        query = function(*[None] * len(inspect.signature(function).parameters))
        return _node(
            function,
            {"kind": "sql", "layer": layer, "sql": textwrap.dedent(query).strip("\n")},
        )

    return decorate


def python(*, layer):
    """A silver or gold node in Python: rows in, rows out (isolated runner, #423)."""
    return lambda function: _node(
        function, {"kind": "python", "layer": layer, "code": None}
    )


def load(path):
    """Runs the pipeline file at ``path`` and returns its spec as the platform's JSON."""
    global _spec
    _spec = {"format": FORMAT, "nodes": []}
    try:
        module = runpy.run_path(path)
        if "key" not in _spec or not _spec["nodes"]:
            raise ValueError(f"{path}: no pipeline(...) header or no node")
        _spec["doc"] = inspect.cleandoc(module.get("__doc__") or "")
        return _spec
    finally:
        _spec = None
