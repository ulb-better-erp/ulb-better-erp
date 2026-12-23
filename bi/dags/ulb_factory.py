"""The one DAG factory of the BI platform (#376, PIPE-05,
okf/architecture/bi-pipelines.md): every deployed pipeline becomes one DAG,
every node one task. No DAG carries its own logic; the pipelines, their
deployed versions and the table of every node come from the platform
(``GET /api/bi/deployed-pipelines``), read with the technical account's
token (a reader token, GET only). The SQL comes from ``ulb_plan``.

Secrets are files, never values: the platform's token in
``ULB_API_TOKEN_FILE`` (written by the platform's ``bi:airflow-token``),
``bi_pipeline_url`` for the warehouse in ``/run/bi-secrets``. Requests go
to ``ULB_API_URL`` (the platform's proxy) with the ``Host`` of
``ULB_APP_URL``, the only one the platform trusts. Without the address or
the token there are no DAGs.
"""

import datetime
import json
import logging
import os
import pathlib
import urllib.error
import urllib.request

from ulb_plan import (
    SWEEP_DAG,
    dag_of,
    drop,
    insert_rows,
    lake_cleanup,
    stale_query,
    targets_of,
)

SECRETS = pathlib.Path(os.environ.get("ULB_BI_SECRETS", "/run/bi-secrets"))
API = os.environ.get("ULB_API_URL", "")
TOKEN_FILE = pathlib.Path(
    os.environ.get("ULB_API_TOKEN_FILE", "/run/ulb-api/ulb_api_token")
)
APP_URL = os.environ.get("ULB_APP_URL", "")
TIMEOUT = 20

log = logging.getLogger(__name__)


def secret(name):
    path = SECRETS / name
    return path.read_text().strip() if path.is_file() else ""


class NoRedirect(urllib.request.HTTPRedirectHandler):
    """The token goes to the platform's address only, never to another."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        raise urllib.error.HTTPError(newurl, code, "redirect refused", headers, fp)


OPENER = urllib.request.build_opener(NoRedirect)


def refuse_constant(name):
    raise ValueError(f"JSON constant {name} is not allowed")


def token():
    return TOKEN_FILE.read_text().strip() if TOKEN_FILE.is_file() else ""


def host_header(app_url):
    """The authority of the platform's own address: it trusts only that Host."""
    rest = app_url.split("://", 1)[-1]
    return rest.split("/", 1)[0]


def get(path):
    request = urllib.request.Request(
        API.rstrip("/") + path,
        headers={
            "Authorization": f"Bearer {token()}",
            "Accept": "application/json",
            **({"Host": host_header(APP_URL)} if APP_URL else {}),
        },
    )
    with OPENER.open(request, timeout=TIMEOUT) as answer:
        return json.load(answer, parse_constant=refuse_constant)


def rows_of(answer):
    """The records of an API answer: a list, or the one list of an object."""
    if isinstance(answer, list):
        return answer
    lists = (
        [v for v in answer.values() if isinstance(v, list)]
        if isinstance(answer, dict)
        else []
    )
    if len(lists) != 1:
        raise ValueError("the answer holds no single list of records")
    return lists[0]


def deployed():
    """The deployed pipelines; none when the platform could not say."""
    return listed() or []


def answer():
    """The platform's answer about the deployed pipelines, or None when it
    could not say: then there are no DAGs and no sweep."""
    if not API or not token():
        return None
    try:
        answered = get("/api/bi/deployed-pipelines")
    except Exception:  # no DAGs is safer than a half list
        log.exception("the platform's deployed pipelines could not be read")
        return None
    if not isinstance(answered, dict) or not isinstance(
        answered.get("pipelines"), list
    ):
        return None
    return answered


def listed():
    """The deployed pipelines, or None when the platform could not say."""
    answered = answer()
    return None if answered is None else answered["pipelines"]


def run_task(task):
    """One node in one transaction: the records first, then the SQL."""
    import psycopg2

    rows = rows_of(get(task["api"])) if task["kind"] == "source" else None
    connection = psycopg2.connect(secret("bi_pipeline_url"))
    try:
        with connection, connection.cursor() as cursor:
            for statement in task["statements"]:
                cursor.execute(statement)
            if rows is not None:
                for statement in insert_rows(task["table"], rows):
                    cursor.execute(statement)
    finally:
        connection.close()


def build():
    from airflow.providers.standard.operators.python import PythonOperator
    from airflow.sdk import DAG

    pipelines = listed()
    if pipelines is None:
        return
    PythonOperator = untemplated(PythonOperator)
    sweeper = sweep_dag(DAG, PythonOperator)
    globals()[sweeper.dag_id] = sweeper
    targets = targets_of(pipelines)
    for pipeline in pipelines:
        try:
            dag = dag_for(dag_of(pipeline, targets), DAG, PythonOperator)
        except Exception:  # one broken pipeline never stops the others
            log.exception("pipeline %s has no DAG", pipeline.get("key"))
            continue
        globals()[dag.dag_id] = dag


def untemplated(operator):
    """The operator without templated fields: Airflow renders `op_kwargs`
    as a Jinja template, and a task's statements are text the platform
    checked as SQL, never a template."""

    class Untemplated(operator):
        template_fields = ()

    return Untemplated


def stale(pipelines):
    """The objects no node of ``pipelines`` writes, as rows of the catalog."""
    import psycopg2

    connection = psycopg2.connect(secret("bi_pipeline_url"))
    try:
        with connection, connection.cursor() as cursor:
            cursor.execute(stale_query(pipelines))
            return cursor.fetchall()
    finally:
        connection.close()


def run_sweep():
    """Drops what no deployed node writes, by the list as it is now, then
    lets DuckLake forget the dropped rows (B10). Only a complete list
    decides: an account that lost a key or a clearance sees fewer pipelines
    and must not wipe their tables, so the task fails instead and says why.
    One object per transaction (DuckDB has no subtransactions), so one that
    cannot be dropped does not keep the others; the task then fails naming
    it."""
    answered = answer()
    if answered is None or answered.get("complete") is not True:
        raise RuntimeError(
            "the platform's list is missing or not complete (the account lacks "
            "a key or does not see every deployed pipeline): nothing is dropped"
        )
    failed = []
    for schema, name, kind in stale(answered["pipelines"]):
        try:
            run_task({"kind": "sql", "statements": [drop(schema, name, kind)]})
        except Exception as error:  # the others still go
            log.exception("%s.%s was not dropped", schema, name)
            failed.append(f"{schema}.{name} ({error})")
    for statement in lake_cleanup():
        try:
            run_task({"kind": "sql", "statements": [statement]})
        except Exception as error:  # still name what was not dropped
            log.exception("the lake was not cleaned")
            failed.append(f"cleanup ({error})")
    if failed:
        raise RuntimeError(f"not dropped: {', '.join(failed)}")


def sweep_dag(DAG, PythonOperator):
    """Every hour, what no deployed node writes leaves the warehouse (B10),
    by the list the platform gives when the task runs."""
    with DAG(
        dag_id=SWEEP_DAG,
        description="Drops the tables no deployed pipeline writes",
        schedule="@hourly",
        start_date=datetime.datetime(2026, 1, 1, tzinfo=datetime.timezone.utc),
        catchup=False,
        tags=["ulb"],
        # A security duty (B10): never left paused for an operator to
        # notice, whatever DAGS_ARE_PAUSED_AT_CREATION says (#1045).
        is_paused_upon_creation=False,
    ) as dag:
        PythonOperator(task_id="sweep", python_callable=run_sweep)
    return dag


def dag_for(spec, DAG, PythonOperator):
    with DAG(
        dag_id=spec["dag_id"],
        description=f"{spec['title']} (version {spec['version']})",
        schedule=spec["schedule"],
        start_date=datetime.datetime(2026, 1, 1, tzinfo=datetime.timezone.utc),
        catchup=False,
        tags=["ulb", f"v{spec['version']}"],
    ) as dag:
        operators = {
            task["task_id"]: PythonOperator(
                task_id=task["task_id"],
                python_callable=run_task,
                op_kwargs={"task": task},
            )
            for task in spec["tasks"]
        }
        for task in spec["tasks"]:
            for upstream in task["upstream"]:
                operators[upstream] >> operators[task["task_id"]]
    return dag


build()
