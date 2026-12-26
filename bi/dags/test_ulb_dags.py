"""Tests of the DAG factory and its plan (#376 review), run by
``tests/bi_pipelines_local.rs``: python3 -I -B bi/dags/test_ulb_dags.py.
Airflow is not needed: its two classes are stand-ins."""

import http.server
import importlib
import json
import os
import pathlib
import sys
import tempfile
import threading
import types
import typing
import unittest
import urllib.error

DAGS = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(DAGS))
os.environ["no_proxy"] = os.environ["NO_PROXY"] = "127.0.0.1,localhost"

import ulb_plan


def pipeline(key, nodes, targets):
    return {
        "key": key,
        "version": 1,
        "spec": {"title": key, "schedule": "@daily", "nodes": nodes},
        "targets": [
            {"node": node, "schema": schema, "table": node}
            for node, schema in targets.items()
        ],
    }


SOURCE = {"name": "raw", "inputs": [], "kind": "source", "api": "/api/x"}
SILVER = {
    "name": "clean",
    "inputs": ["raw"],
    "kind": "sql",
    "sql": "SELECT doc\nFROM {raw}",
}
GOLD = {
    "name": "per_day",
    "inputs": ["clean"],
    "kind": "sql",
    "sql": "SELECT 1 AS n\nFROM {clean}",
}
GOOD = pipeline(
    "good",
    [GOLD, SILVER, SOURCE],
    {"raw": "bronze", "clean": "silver", "per_day": "gold_v2"},
)
PYTHON = {"name": "py", "inputs": [], "kind": "python", "code": "return []"}
BROKEN = pipeline("broken", [PYTHON], {"py": "silver"})


class Plan(unittest.TestCase):
    def test_literal_never_ends_inside_the_text(self):
        for text in ["", "a", "$ulb$", "$ulb$ $ulb_$", "x$ulb_$y"]:
            quoted = ulb_plan.literal(text)
            tag = quoted[: quoted.index("$", 1) + 1]
            self.assertTrue(quoted.startswith(tag) and quoted.endswith(tag))
            self.assertEqual(quoted[len(tag) : -len(tag)], text)
            self.assertNotIn(tag, text)

    def test_ident_takes_plain_names_only(self):
        self.assertEqual(ulb_plan.ident("gold_v2"), "gold_v2")
        for bad in ["", "1a", "_a", "a-b", "a;b", "a b", 'a"', "a.b"]:
            with self.assertRaises(ValueError, msg=bad):
                ulb_plan.ident(bad)

    def test_nodes_and_dags_run_after_what_they_read(self):
        dag = ulb_plan.plan([GOOD])[0]
        self.assertEqual(
            [t["task_id"] for t in dag["tasks"]], ["raw", "clean", "per_day"]
        )
        reader = pipeline(
            "reader",
            [
                {
                    "name": "more",
                    "inputs": ["per_day"],
                    "kind": "sql",
                    "sql": "SELECT n\nFROM {per_day}",
                }
            ],
            {"more": "gold_v2"},
        )
        dags = ulb_plan.plan([reader, GOOD])
        self.assertEqual(
            [d["dag_id"] for d in ulb_plan.by_reads(dags)], ["ulb_good", "ulb_reader"]
        )

    def test_a_cycle_is_refused(self):
        a = {"name": "a", "inputs": ["b"], "kind": "sql", "sql": "SELECT 1\nFROM {b}"}
        b = {"name": "b", "inputs": ["a"], "kind": "sql", "sql": "SELECT 1\nFROM {a}"}
        with self.assertRaises(ValueError):
            ulb_plan.ordered([a, b])
        one = pipeline("one", [dict(a, inputs=["b"])], {"a": "silver"})
        two = pipeline("two", [dict(b, inputs=["a"])], {"b": "silver"})
        with self.assertRaises(ValueError):
            ulb_plan.by_reads(ulb_plan.plan([one, two]))

    def test_only_bronze_and_silver_are_lake_tables(self):
        statements = "\n".join(
            s for t in ulb_plan.plan([GOOD])[0]["tasks"] for s in t["statements"]
        )
        self.assertIn(
            "CREATE TABLE bronze.raw (doc json NOT NULL) USING ducklake;", statements
        )
        self.assertIn("CREATE TABLE silver.clean USING ducklake AS", statements)
        self.assertIn("CREATE TABLE gold_v2.per_day AS", statements)
        plain = ulb_plan.plan([GOOD], ducklake=False)[0]
        self.assertNotIn("ducklake", json.dumps(plain))

    def test_python_nodes_are_refused(self):
        with self.assertRaises(ValueError):
            ulb_plan.plan([BROKEN])

    def test_records_hold_no_nan(self):
        for bad in [float("nan"), float("inf")]:
            with self.assertRaises(ValueError):
                ulb_plan.insert_rows("bronze.raw", [{"a": bad}])

    def test_the_sweep_keeps_exactly_the_deployed_tables(self):
        for statement in [ulb_plan.sweep([GOOD]), ulb_plan.stale_query([GOOD])]:
            self.assertIn("ORDER BY c.relkind IN ('v', 'm') DESC", statement)
            self.assertIn(
                "NOT IN (VALUES ('bronze', 'raw'), ('gold_v2', 'per_day'), "
                "('silver', 'clean'))",
                statement,
            )
            self.assertIn("n.nspname IN ('bronze', 'silver')", statement)
            self.assertIn("n.nspname ~ '^gold_v[0-9]+$'", statement)
            self.assertIn("c.relkind IN ('r', 'p', 'v', 'm', 'f')", statement)
        self.assertNotIn("NOT IN", ulb_plan.sweep([]), "nothing deployed: all goes")
        for table in ["x'); DROP TABLE y; --", "1x", "_x", "Raw", "é", "a" * 64, None]:
            bad = pipeline("bad", [{**SOURCE, "name": "odd"}], {"odd": "bronze"})
            bad["targets"][0]["table"] = table
            with self.assertRaises(ValueError, msg=table):
                ulb_plan.ident(table)
            self.assertEqual(
                ulb_plan.sweep([bad, GOOD]),
                ulb_plan.sweep([GOOD]),
                "an odd name is left out, the others are kept and swept",
            )
        self.assertEqual(ulb_plan.sweep([{"key": "x"}, GOOD]), ulb_plan.sweep([GOOD]))
        self.assertEqual(ulb_plan.ident("a" * 63), "a" * 63)

    def test_the_script_sweeps_after_every_pipeline_then_cleans_the_lake(self):
        lines = list(ulb_plan.script([GOOD], True, None, "0 seconds"))
        self.assertEqual(lines[-3], ulb_plan.sweep([GOOD]))
        self.assertEqual(lines[-2:], ulb_plan.lake_cleanup("0 seconds"))
        self.assertIn("cleanup_old_files('0 seconds')", lines[-1])
        self.assertEqual(sum("DO $ulb$" in line for line in lines), 1)
        plain = list(ulb_plan.script([GOOD], False, None))
        self.assertEqual(plain[-1], ulb_plan.sweep([GOOD]), "no DuckLake, no cleanup")
        for bad in ["1 hour'); DROP TABLE x; --", "1 week", ""]:
            with self.assertRaises(ValueError, msg=bad):
                ulb_plan.lake_cleanup(bad)

    def test_records_load_as_values_in_chunks(self):
        self.assertEqual(ulb_plan.insert_rows("bronze.raw", []), [])
        one = ulb_plan.insert_rows("bronze.raw", [{"a": "$ulb$"}])
        self.assertEqual(len(one), 1)
        self.assertTrue(one[0].startswith("INSERT INTO bronze.raw (doc) VALUES ("))
        self.assertNotIn("json_array_elements", one[0])
        rows = [{"n": n} for n in range(ulb_plan.ROWS_PER_INSERT * 2 + 1)]
        chunks = ulb_plan.insert_rows("bronze.raw", rows)
        self.assertEqual(len(chunks), 3)
        self.assertEqual(sum(c.count("::json)") for c in chunks), len(rows))


class Braces(unittest.TestCase):
    """A stored version the platform's check never read (#866) gets no
    task whose SQL Airflow could render as a template."""

    def test_sql_that_opens_a_template_gets_no_statement(self):
        targets = {
            "a": {"node": "a", "schema": "bronze", "table": "a"},
            "b": {"node": "b", "schema": "silver", "table": "b"},
        }
        for brace in ["{{ 1 }}", "{% x %}", "{# x #}", "{{", "'{{ conn }}'", "{{{a}"]:
            node = {
                "name": "b",
                "kind": "sql",
                "inputs": ["a"],
                "sql": f"SELECT doc, {brace}\nFROM {{a}}",
            }
            with self.assertRaises(ValueError, msg=brace):
                ulb_plan.node_statements(node, targets, True)
        node = {"name": "b", "kind": "sql", "inputs": ["a"], "sql": "SELECT doc\nFROM {a}"}
        for statement in ulb_plan.node_statements(node, targets, True):
            self.assertNotIn("{", statement)
        node["sql"] = "SELECT '{}'::jsonb AS doc\nFROM {a}"
        self.assertEqual(len(ulb_plan.node_statements(node, targets, True)), 2)


class Stand:
    """A stand-in for Airflow's DAG and operator."""

    made: typing.ClassVar[list] = []

    def __init__(self, **kwargs):
        self.__dict__.update(kwargs)
        self.after = []
        Stand.made.append(self)

    def __enter__(self):
        return self

    def __exit__(self, *_):
        return False

    def __rshift__(self, other):
        other.after.append(self.task_id)
        return other


def factory():
    for name in [
        "airflow",
        "airflow.sdk",
        "airflow.providers",
        "airflow.providers.standard",
    ]:
        sys.modules.setdefault(name, types.ModuleType(name))
    operators = types.ModuleType("airflow.providers.standard.operators.python")
    operators.PythonOperator = Stand
    sys.modules["airflow.providers.standard.operators"] = types.ModuleType("x")
    sys.modules["airflow.providers.standard.operators.python"] = operators
    sys.modules["airflow.sdk"].DAG = Stand
    sys.modules.pop("ulb_factory", None)
    Stand.made.clear()
    return importlib.import_module("ulb_factory")


class Factory(unittest.TestCase):
    def test_without_address_or_token_there_are_no_dags(self):
        f = factory()
        self.assertEqual(f.deployed(), [])

    def test_one_broken_pipeline_never_stops_the_others(self):
        f = factory()
        f.deployed = lambda: [BROKEN, GOOD]
        f.listed = f.deployed
        f.build()
        self.assertIn("ulb_good", vars(f))
        self.assertNotIn("ulb_broken", vars(f))
        tasks = {s.task_id: s.after for s in Stand.made if hasattr(s, "task_id")}
        self.assertEqual(tasks["per_day"], ["clean"])

    def test_no_task_field_is_a_template(self):
        """Airflow renders an operator's `template_fields` with Jinja; the
        statements are checked SQL, so no operator of the factory has one."""
        f = factory()
        f.listed = lambda: [GOOD]
        f.build()
        made = [s for s in Stand.made if hasattr(s, "task_id")]
        self.assertIn("sweep", [s.task_id for s in made])
        self.assertGreater(len(made), 1)
        for operator in made:
            self.assertEqual(type(operator).template_fields, (), operator.task_id)

    def test_without_a_list_there_is_no_sweep(self):
        f = factory()
        self.assertIsNone(f.listed())
        f.build()
        self.assertEqual(Stand.made, [], "no DAG, and no sweep")

    def test_an_odd_pipeline_never_stops_the_others_or_the_sweep(self):
        odd = pipeline("odd", [{**SOURCE, "name": "odd_raw"}], {"odd_raw": "bronze"})
        odd["targets"][0]["table"] = "1x"
        f = factory()
        f.listed = lambda: [odd, GOOD]
        f.build()
        self.assertIn("ulb_good", vars(f))
        self.assertNotIn("ulb_odd", vars(f))
        sweeper = vars(f)[ulb_plan.SWEEP_DAG]
        self.assertEqual(sweeper.schedule, "@hourly")

    def sweep_with(self, answered, rows=(), refused=()):
        f = factory()
        log = []
        f.answer = lambda: answered
        f.stale = lambda pipelines: log.append(("stale", pipelines)) or list(rows)

        def run_task(task):
            for statement in task["statements"]:
                if any(name in statement for name in refused):
                    raise RuntimeError("must be owner")
                log.append(statement)

        f.run_task = run_task
        return f, log

    def test_the_sweep_drops_only_by_a_complete_list_read_when_it_runs(self):
        for answered in [
            None,
            {"pipelines": [GOOD]},
            {"pipelines": [], "complete": False},
            {"pipelines": [], "complete": "true"},
        ]:
            f, log = self.sweep_with(answered, [("gold_v1", "x", "r")])
            with self.assertRaises(RuntimeError, msg=answered):
                f.run_sweep()
            self.assertEqual(log, [], "nothing ran")
        f, log = self.sweep_with(
            {"pipelines": [GOOD], "complete": True},
            [("gold_v1", "v", "v"), ("silver", "old", "r")],
        )
        f.run_sweep()
        self.assertEqual(
            log,
            [
                ("stale", [GOOD]),
                'DROP VIEW "gold_v1"."v";',
                'DROP TABLE "silver"."old";',
                *ulb_plan.lake_cleanup(),
            ],
        )

    def test_one_object_that_stays_never_keeps_the_others(self):
        f, log = self.sweep_with(
            {"pipelines": [], "complete": True},
            [("gold_v1", "kept", "r"), ("gold_v1", "gone", "r")],
            refused=["kept"],
        )
        with self.assertRaisesRegex(RuntimeError, "gold_v1.kept"):
            f.run_sweep()
        self.assertIn('DROP TABLE "gold_v1"."gone";', log)
        self.assertEqual(log[-2:], ulb_plan.lake_cleanup(), "the lake is cleaned")

    def test_stale_reads_the_catalog_and_closes_its_connection(self):
        f = factory()
        log = []

        class Cursor:
            def __enter__(self):
                return self

            def __exit__(self, *_):
                return False

            def execute(self, statement):
                log.append(statement)

            def fetchall(self):
                return [("silver", "old", "r")]

        class Connection(Cursor):
            def cursor(self):
                return Cursor()

            def close(self):
                log.append("close")

        psycopg2 = types.ModuleType("psycopg2")
        psycopg2.connect = lambda _url: Connection()
        sys.modules["psycopg2"] = psycopg2
        self.assertEqual(f.stale([GOOD]), [("silver", "old", "r")])
        self.assertEqual(log, [ulb_plan.stale_query([GOOD]), "close"])

    def test_a_failed_cleanup_still_names_what_stays(self):
        f, _ = self.sweep_with(
            {"pipelines": [], "complete": True},
            [("gold_v1", "kept", "r")],
            refused=["kept", "expire_snapshots", "cleanup_old_files"],
        )
        with self.assertRaisesRegex(RuntimeError, r"gold_v1.kept.*cleanup.*cleanup"):
            f.run_sweep()

    def test_a_dropped_name_is_always_quoted(self):
        self.assertEqual(
            ulb_plan.drop("gold_v1", 'A"b', "m"),
            'DROP MATERIALIZED VIEW "gold_v1"."A""b";',
        )
        self.assertEqual(ulb_plan.drop("bronze", "t", "p"), 'DROP TABLE "bronze"."t";')
        self.assertEqual(
            ulb_plan.drop("bronze", "t", "f"), 'DROP FOREIGN TABLE "bronze"."t";'
        )

    def test_a_list_that_is_none_or_broken_is_no_list(self):
        f = factory()
        f.API = "http://127.0.0.1:9"
        f.token = lambda: "t0ken"
        for answered in [{"pipelines": "x"}, {"pipelines": None}, [GOOD], "x"]:
            f.get = lambda _path, answered=answered: answered
            self.assertIsNone(f.listed())
            self.assertEqual(f.deployed(), [])
        f.get = lambda _path: {"pipelines": [GOOD], "complete": True}
        self.assertEqual(f.listed(), [GOOD])
        self.assertEqual(f.deployed(), [GOOD])

        def broken(_path):
            raise OSError("down")

        f.get = broken
        self.assertIsNone(f.listed())

    def test_records_are_one_list(self):
        f = factory()
        self.assertEqual(f.rows_of([1]), [1])
        self.assertEqual(f.rows_of({"total": 1, "rows": [1]}), [1])
        for bad in [{"a": [1], "b": [2]}, {"a": 1}, "text", 3]:
            with self.assertRaises(ValueError, msg=bad):
                f.rows_of(bad)

    def test_the_token_never_follows_a_redirect(self):
        seen = []

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                seen.append(
                    (
                        self.path,
                        self.headers.get("Authorization"),
                        self.headers.get("Host"),
                    )
                )
                if self.path == "/api/away":
                    self.send_response(302)
                    self.send_header("Location", "/elsewhere")
                    self.end_headers()
                    return
                body = b'{"a": NaN}' if self.path == "/api/nan" else b"[1]"
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        server = http.server.HTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        with tempfile.TemporaryDirectory() as secrets:
            pathlib.Path(secrets, "ulb_api_token").write_text("t0ken\n")
            f = factory()
            f.TOKEN_FILE = pathlib.Path(secrets, "ulb_api_token")
            f.API = f"http://127.0.0.1:{server.server_port}"
            f.APP_URL = "https://erp.example:8443/path"
            self.assertEqual(f.get("/api/ok"), [1])
            with self.assertRaises(urllib.error.HTTPError):
                f.get("/api/away")
            with self.assertRaises(ValueError):
                f.get("/api/nan")
        server.shutdown()
        server.server_close()
        self.assertEqual(seen[0], ("/api/ok", "Bearer t0ken", "erp.example:8443"))
        self.assertNotIn("/elsewhere", [path for path, *_ in seen])

    def test_the_host_is_the_authority_of_the_platforms_address(self):
        f = factory()
        for url, host in [
            ("http://localhost:8000", "localhost:8000"),
            ("https://erp.example/", "erp.example"),
            ("https://erp.example:8443/a/b", "erp.example:8443"),
        ]:
            self.assertEqual(f.host_header(url), host)

    def test_a_node_runs_in_one_transaction_and_closes_its_connection(self):
        f = factory()
        log = []

        class Cursor:
            def __enter__(self):
                return self

            def __exit__(self, *_):
                return False

            def execute(self, statement):
                if "boom" in statement:
                    raise RuntimeError(statement)
                log.append(statement.split()[0])

        class Connection:
            def __enter__(self):
                return self

            def __exit__(self, kind, *_):
                log.append("rollback" if kind else "commit")

            def cursor(self):
                return Cursor()

            def close(self):
                log.append("close")

        psycopg2 = types.ModuleType("psycopg2")
        psycopg2.connect = lambda _url: Connection()
        sys.modules["psycopg2"] = psycopg2
        f.get = lambda _path: {"rows": [{"a": 1}]}
        source = ulb_plan.plan([GOOD])[0]["tasks"][0]
        f.run_task(source)
        self.assertEqual(log, ["DROP", "CREATE", "INSERT", "commit", "close"])
        log.clear()
        with self.assertRaises(RuntimeError):
            f.run_task({"kind": "sql", "statements": ["DROP x;", "boom"]})
        self.assertEqual(log, ["DROP", "rollback", "close"])


class Fixtures(unittest.TestCase):
    def test_a_fixture_is_found_per_pipeline_or_in_one_pipelines_directory(self):
        with tempfile.TemporaryDirectory() as root:
            base = pathlib.Path(root)
            (base / "first").mkdir()
            (base / "first" / "src.json").write_text("[]")
            (base / "src.json").write_text("[]")
            self.assertEqual(
                ulb_plan.fixture(root, "ulb_first", "src"), base / "first" / "src.json"
            )
            self.assertEqual(ulb_plan.fixture(root, "ulb_other", "src"), base / "src.json")
            self.assertIsNone(ulb_plan.fixture(root, "ulb_first", "missing"))
            self.assertIsNone(ulb_plan.fixture(None, "ulb_first", "src"))
            self.assertIsNone(ulb_plan.fixture(root, "ulb_first", ""))


class SecurityDuties(unittest.TestCase):
    """#1045: a DAG that carries a security duty runs on a fresh stack.
    compose.bi.yaml pauses new DAGs, so such a DAG must be created
    unpaused, or the control is scheduled but never active."""

    DUTIES: typing.ClassVar[set] = {"run_sweep"}

    def duty_dags(self, f):
        """Every DAG the factory made that holds a task whose callable is a
        security duty (the DAG opened last before the task)."""
        found, current = {}, None
        for made in Stand.made:
            if hasattr(made, "dag_id"):
                current = made
            elif hasattr(made, "task_id"):
                callable_ = getattr(made, "python_callable", None)
                if getattr(callable_, "__name__", None) in self.DUTIES:
                    self.assertIsNotNone(current, made.task_id)
                    found[current.dag_id] = current
        return found

    def test_every_dag_with_a_security_duty_is_created_unpaused(self):
        f = factory()
        f.listed = lambda: [GOOD]
        f.build()
        duties = self.duty_dags(f)
        self.assertIn(ulb_plan.SWEEP_DAG, duties, "the sweep carries a duty")
        self.assertIs(vars(f)[ulb_plan.SWEEP_DAG], duties[ulb_plan.SWEEP_DAG])
        for dag_id, dag in duties.items():
            self.assertIs(
                getattr(dag, "is_paused_upon_creation", None),
                False,
                f"{dag_id} must be created unpaused",
            )


if __name__ == "__main__":
    unittest.main()
