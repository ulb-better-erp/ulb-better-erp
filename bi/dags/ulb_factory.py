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

from ulb_plan import dag_of, insert_rows, targets_of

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
    if not API or not token():
        return []
    try:
        return get("/api/bi/deployed-pipelines")["pipelines"]
    except Exception:  # no DAGs is safer than a half list
        log.exception("the platform's deployed pipelines could not be read")
        return []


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

    pipelines = deployed()
    targets = targets_of(pipelines)
    for pipeline in pipelines:
        try:
            dag = dag_for(dag_of(pipeline, targets), DAG, untemplated(PythonOperator))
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
