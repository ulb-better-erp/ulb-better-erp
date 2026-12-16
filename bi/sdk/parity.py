"""CI check: the SDK reads every curated pipeline as the platform does.

Usage: python3 -I -B bi/sdk/parity.py <pipelines-dir> <json-dir>
where <json-dir> holds `cargo xtask bi-pipelines <dir> --json <json-dir>`.
Python nodes' code is compared by the platform only (the SDK records None).
"""

import json
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).parent))

import ulb_pipelines


def main(pipelines, out):
    problems = []
    files = sorted(pathlib.Path(pipelines).glob("*.py"))
    for path in files:
        ours = ulb_pipelines.load(str(path))
        theirs = json.loads((pathlib.Path(out) / f"{path.stem}.json").read_text())
        for node in theirs["nodes"]:
            if node["kind"] == "python":
                node["code"] = None
        if ours != theirs:
            problems.append(
                f"{path}: the SDK reads\n{json.dumps(ours, indent=2)}\nthe platform reads\n{json.dumps(theirs, indent=2)}"
            )
    for problem in problems:
        print(problem, file=sys.stderr)
    print(f"{len(files)} pipelines compared, {len(problems)} differ", file=sys.stderr)
    return 1 if problems or not files else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
