"""Runs a pipeline file on a local PostgreSQL (PIPE-14, #425).

Usage: python3 -I -B bi/sdk/local_run.py <pipeline.py> [--fixtures <dir>] | psql <database-url>

Prints one SQL script: the schemas bronze, silver and gold, then every
node in the order of its inputs. A source node loads ``<dir>/<node>.json``
(a JSON array, one ``doc`` row per element) instead of calling the
platform's API; an SQL node becomes ``CREATE TABLE <layer>.<table> AS``
its query with every ``{input}`` replaced by the input's table. Locally
gold is one schema ``gold``; on the platform its schema follows the data
class (okf/architecture/bi-pipelines.md). Python nodes run only in the
platform's isolated runner (#423); inputs of other pipelines need the
other pipeline run first.
"""

import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))

import ulb_pipelines


def table(name):
    layer, rest = name.split("_", 1)
    return f"{layer}.{rest}"


def ordered(nodes):
    done, out, pending = set(), [], list(nodes)
    while pending:
        ready = [
            n
            for n in pending
            if all(
                i in done or i not in {m["name"] for m in nodes} for i in n["inputs"]
            )
        ]
        if not ready:
            raise SystemExit("the nodes read each other in a cycle")
        for node in ready:
            out.append(node)
            done.add(node["name"])
            pending.remove(node)
    return out


def literal(text):
    tag = "ulb"
    while f"${tag}$" in text:
        tag += "_"
    return f"${tag}${text}${tag}$"


def statements(spec, fixtures):
    yield "CREATE SCHEMA IF NOT EXISTS bronze;"
    yield "CREATE SCHEMA IF NOT EXISTS silver;"
    yield "CREATE SCHEMA IF NOT EXISTS gold;"
    for node in ordered(spec["nodes"]):
        target = table(node["name"])
        yield f"DROP TABLE IF EXISTS {target};"
        if node["kind"] == "source":
            yield f"CREATE TABLE {target} (doc jsonb NOT NULL);"
            path = pathlib.Path(fixtures or ".") / f"{node['name']}.json"
            if fixtures and path.is_file():
                rows = json.dumps(json.loads(path.read_text()))
                yield f"INSERT INTO {target} (doc) SELECT jsonb_array_elements({literal(rows)}::jsonb);"
        elif node["kind"] == "sql":
            query = node["sql"]
            for name in node["inputs"]:
                query = query.replace("{" + name + "}", table(name))
            yield f"CREATE TABLE {target} AS\n{query};"
        else:
            raise SystemExit(
                f"node {node['name']}: python nodes run only in the platform's runner (#423)"
            )


def main(argv):
    if len(argv) not in (1, 3) or (len(argv) == 3 and argv[1] != "--fixtures"):
        print(__doc__.strip().splitlines()[2], file=sys.stderr)
        return 2
    spec = ulb_pipelines.load(argv[0])
    print("\n".join(statements(spec, argv[2] if len(argv) == 3 else None)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
