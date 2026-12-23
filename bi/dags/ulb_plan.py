"""The plan of the DAG factory (#376, PIPE-05): from the deployed pipelines
the platform lists (``GET /api/bi/deployed-pipelines``) to one DAG per
pipeline and one task per node, with the SQL each task runs. Standard
library only, so the factory (``ulb_factory.py``) and the tests share it.

Usage: python3 -I -B bi/dags/ulb_plan.py <deployed.json> [--plain] [--fixtures <dir>] [--retention <interval>]

Prints the whole plan as one SQL script, every pipeline after the ones it
reads from, then the sweep of tables no deployed node writes and the
DuckLake cleanup (``--retention``, default 1 hour). A source node loads
``<dir>/<node>.json`` instead of calling the platform. ``--plain`` leaves
out ``USING ducklake`` and the cleanup, for PostgreSQL without pg_ducklake
(BI-02: every pipeline also runs there).

The platform decides every table: the target of a node (bronze, silver or
the gold schema of its class) comes from the list, never from the file,
so a pipeline cannot write a gold table below its class (P3).
"""

import json
import pathlib
import re
import sys

DUCKLAKE_LAYERS = ("bronze", "silver")


def literal(text):
    tag = "ulb"
    while f"${tag}$" in text:
        tag += "_"
    return f"${tag}${text}${tag}$"


def ident(name):
    """A name PostgreSQL keeps as written: unquoted, it is neither folded nor
    cut, so the sweep compares what the tables are really called."""
    if not isinstance(name, str) or not re.fullmatch(r"[a-z][a-z0-9_]{0,62}", name):
        raise ValueError(f"not a plain name: {name!r}")
    return name


def qualified(target):
    return f"{ident(target['schema'])}.{ident(target['table'])}"


def ordered(nodes):
    names = {node["name"] for node in nodes}
    done, out, pending = set(), [], list(nodes)
    while pending:
        ready = [
            n for n in pending if all(i in done or i not in names for i in n["inputs"])
        ]
        if not ready:
            raise ValueError("the nodes read each other in a cycle")
        for node in ready:
            out.append(node)
            done.add(node["name"])
            pending.remove(node)
    return out


def using(target, ducklake):
    """Bronze and silver are DuckLake tables; gold stays a heap table (B4)."""
    return " USING ducklake" if ducklake and target["schema"] in DUCKLAKE_LAYERS else ""


def node_statements(node, targets, ducklake):
    """The SQL of one node; a source node's rows come from the task."""
    target = targets[node["name"]]
    table = qualified(target)
    clause = using(target, ducklake)
    if node["kind"] == "source":
        return [
            f"DROP TABLE IF EXISTS {table};",
            f"CREATE TABLE {table} (doc json NOT NULL){clause};",
        ]
    if node["kind"] == "sql":
        query = node["sql"]
        for name in node["inputs"]:
            query = query.replace("{" + name + "}", qualified(targets[name]))
        if any(mark in query for mark in ("{{", "{%", "{#")):
            # Airflow can render these as a template; the platform's check
            # refuses them, and a stored version it never read gets no task.
            raise ValueError(f"node {node['name']}: the SQL opens a template")
        return [
            f"DROP TABLE IF EXISTS {table};",
            f"CREATE TABLE {table}{clause} AS\n{query};",
        ]
    raise ValueError(
        f"node {node['name']}: python nodes need the isolated runner (#423)"
    )


def targets_of(deployed):
    """The table of every node of every deployed pipeline, by node name."""
    return {t["node"]: t for pipeline in deployed for t in pipeline.get("targets", [])}


def dag_of(pipeline, targets, ducklake=True):
    """The DAG of one deployed pipeline: id, schedule and its tasks in order."""
    spec = pipeline["spec"]
    own = {node["name"] for node in spec["nodes"]}
    tasks = [
        {
            "task_id": node["name"],
            "upstream": [i for i in node["inputs"] if i in own],
            "kind": node["kind"],
            "api": node.get("api"),
            "table": qualified(targets[node["name"]]),
            "statements": node_statements(node, targets, ducklake),
        }
        for node in ordered(spec["nodes"])
    ]
    return {
        "dag_id": f"ulb_{ident(pipeline['key'])}",
        "version": pipeline["version"],
        "title": spec.get("title", ""),
        "schedule": spec.get("schedule"),
        "reads": sorted(
            {i for n in spec["nodes"] for i in n["inputs"] if i not in own}
        ),
        "tasks": tasks,
    }


def plan(deployed, ducklake=True):
    """One DAG per deployed pipeline."""
    targets = targets_of(deployed)
    return [dag_of(pipeline, targets, ducklake) for pipeline in deployed]


def by_reads(dags):
    """The DAGs, each after the DAGs whose tables it reads."""
    writer = {t["task_id"]: d["dag_id"] for d in dags for t in d["tasks"]}
    done, out, pending = set(), [], list(dags)
    while pending:
        ready = [
            d
            for d in pending
            if all(writer.get(r) in done or r not in writer for r in d["reads"])
        ]
        if not ready:
            raise ValueError("the pipelines read each other in a cycle")
        for dag in ready:
            out.append(dag)
            done.add(dag["dag_id"])
            pending.remove(dag)
    return out


ROWS_PER_INSERT = 500


def insert_rows(table, rows):
    """Statements loading the records of a source, one JSON document per row.

    Plain ``VALUES``: DuckLake tables are written through DuckDB, which has
    no ``json_array_elements``, and PostgreSQL reads the same. JSON has no
    NaN or Infinity."""
    values = [literal(json.dumps(row, allow_nan=False)) for row in rows]
    return [
        f"INSERT INTO {table} (doc) VALUES "
        + ", ".join(f"({value}::json)" for value in values[at : at + ROWS_PER_INSERT])
        + ";"
        for at in range(0, len(values), ROWS_PER_INSERT)
    ]


SWEEP_DAG = "ulb_sweep"

# How long DuckLake keeps the snapshots and files of dropped or rebuilt
# tables: long enough for a running task reading an older snapshot.
RETENTION = "1 hour"

KINDS = {"v": "VIEW", "m": "MATERIALIZED VIEW", "f": "FOREIGN TABLE"}


def plain(name):
    """Whether ``ident`` takes ``name``."""
    try:
        return ident(name) == name
    except ValueError:
        return False


def stale_where(deployed):
    """The objects of a layer that no node of ``deployed`` writes. A target
    that is no plain name is left out of the keep list: the plan never
    creates such a table (``qualified``), and one odd pipeline must not
    stop the sweep of all the others."""
    kept = sorted(
        {
            (t.get("schema"), t.get("table"))
            for p in deployed
            for t in p.get("targets", [])
            if plain(t.get("schema")) and plain(t.get("table"))
        }
    )
    rows = ", ".join(f"('{schema}', '{table}')" for schema, table in kept)
    keep = f"\n  AND (n.nspname, c.relname) NOT IN (VALUES {rows})" if rows else ""
    return (
        "FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace\n"
        "WHERE c.relkind IN ('r', 'p', 'v', 'm', 'f') AND NOT c.relispartition\n"
        "  AND (n.nspname IN ('bronze', 'silver') OR n.nspname ~ '^gold_v[0-9]+$')"
        + keep
    )


def sweep(deployed):
    """One statement dropping every table, view or partitioned table of a
    layer that no node of the deployed pipelines writes (B10, P8): a
    pipeline taken back, or left out because a source rose to V4 or left
    the catalog, loses its rows in every layer, not only its DAG. Views go
    first. The engine's own schema (``ducklake``) and every other schema
    stay. No ``EXCEPTION`` block: DuckDB has no subtransactions, so the
    factory drops one object per transaction instead (``drop``)."""
    kinds = " ".join(f"WHEN '{k}' THEN '{v}'" for k, v in KINDS.items())
    where = stale_where(deployed).replace("\n", "\n        ")
    return f"""DO $ulb$
DECLARE
    stale record;
BEGIN
    FOR stale IN
        SELECT n.nspname, c.relname, c.relkind
        {where}
        ORDER BY c.relkind IN ('v', 'm') DESC, 1, 2
    LOOP
        EXECUTE format('DROP %s %I.%I', CASE stale.relkind {kinds} ELSE 'TABLE' END,
            stale.nspname, stale.relname);
    END LOOP;
END
$ulb$;"""


def stale_query(deployed):
    """Schema, name and kind of every object the sweep drops, views first."""
    return (
        f"SELECT n.nspname, c.relname, c.relkind\n{stale_where(deployed)}\n"
        "ORDER BY c.relkind IN ('v', 'm') DESC, 1, 2;"
    )


def quoted(name):
    """A name as PostgreSQL's ``%I`` quotes it: always, doubling quotes."""
    return '"' + str(name).replace('"', '""') + '"'


def drop(schema, name, kind):
    """The statement dropping one stale object (a row of ``stale_query``)."""
    return f"DROP {KINDS.get(kind, 'TABLE')} {quoted(schema)}.{quoted(name)};"


def lake_cleanup(retention=RETENTION):
    """DuckLake keeps a dropped table's rows (inlined rows, Parquet files)
    for time travel until its snapshots expire: expire the snapshots older
    than ``expire_older_than`` (1 hour, set once by docker/bi/initdb.sh)
    and delete the files they leave older than ``retention``, so the rows
    leave the disk too (B10), two to three hours after the drop. Each in
    its own transaction."""
    if not re.fullmatch(r"[0-9]+ (seconds?|minutes?|hours?)", retention):
        raise ValueError(f"not a retention: {retention!r}")
    return [
        "SELECT count(*) FROM ducklake.expire_snapshots();",
        f"SELECT count(*) FROM ducklake.cleanup_old_files('{retention}');",
    ]


def script(deployed, ducklake, fixtures, retention=RETENTION):
    yield "CREATE SCHEMA IF NOT EXISTS bronze;"
    yield "CREATE SCHEMA IF NOT EXISTS silver;"
    schemas = {t["schema"] for p in deployed for t in p["targets"]}
    for schema in sorted(s for s in schemas if s.startswith("gold_")):
        yield f"CREATE SCHEMA IF NOT EXISTS {ident(schema)};"
    for dag in by_reads(plan(deployed, ducklake)):
        for task in dag["tasks"]:
            yield from task["statements"]
            path = fixture(fixtures, dag["dag_id"], task["task_id"])
            if task["kind"] == "source" and path:
                yield from insert_rows(task["table"], json.loads(path.read_text()))
    yield sweep(deployed)
    if ducklake:
        yield from lake_cleanup(retention)


def fixture(fixtures, dag_id, task_id):
    """The records of source ``task_id``: ``<fixtures>/<key>/<task>.json``
    for the pipeline ``key`` of ``dag_id`` (the fixtures root of every
    pipeline), else ``<fixtures>/<task>.json`` (one pipeline's directory);
    ``None`` when there is none."""
    if not fixtures:
        return None
    root = pathlib.Path(fixtures)
    key = dag_id.removeprefix("ulb_")
    for path in (root / key / f"{task_id}.json", root / f"{task_id}.json"):
        if path.is_file():
            return path
    return None


def main(argv):
    args = list(argv)
    ducklake = "--plain" not in args
    args = [a for a in args if a != "--plain"]
    options = {"--fixtures": None, "--retention": RETENTION}
    for option in options:
        if option in args:
            at = args.index(option)
            options[option] = args[at + 1]
            del args[at : at + 2]
    if len(args) != 1:
        usage = [line for line in __doc__.splitlines() if line.startswith("Usage:")]
        print(usage[0], file=sys.stderr)
        return 2
    deployed = json.loads(pathlib.Path(args[0]).read_text())
    if isinstance(deployed, dict):
        deployed = deployed["pipelines"]
    lines = script(deployed, ducklake, options["--fixtures"], options["--retention"])
    print("\n".join(lines))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
