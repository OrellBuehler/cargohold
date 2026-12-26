#!/usr/bin/env python3
import json
import os
import subprocess
import sys
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

DATA, BINARY = Path(sys.argv[1]), sys.argv[2]
KNOWN = {
    "$adapter": "the test apps for email write their messages to the log",
    "plugins": "official plugins come with their own area",
    "storage": "storage adapters come with Files",
    "init": "the `init` of an upload transformer is not part of the data that is compared",
    "upload-dynamic.collections[1].fields": "the field of a plugin, written by hand",
    "upload-dynamic.collections[4].fields": "the field of a plugin, written by hand",
    "mutations": "a function in the source, ported by hand",
    "queries": "a function in the source, ported by hand",
    "supportedTimezones": "a function in the source, ported by hand",
    "useCaseInsensitiveComparison": "a function in the source, ported by hand",
    "typeDefinitions": "a function in the source, ported by hand",
    "autoLogin": "the defaults of the test suites are applied when the app starts",
    "admin.collections[6].admin.components.views.edit.api.tab.condition": "a condition with one answer is that answer",
    "admin.globals[2].admin.components.views.edit.api.tab.condition": "a condition with one answer is that answer",
    "hierarchy.collections[7].admin.components.Icon.clientProps": "server props are not sent, written as client props",
    "hierarchy.collections[7].admin.components.Icon.serverProps": "server props are not sent, written as client props",
    "port-store.hooks.afterInit": "a timer that the original starts while its files are loaded",
    "v4.collections[39].fields[18].name": "a `tabs` field has no name, Payload ignores it",
}


def run(*arguments, text=None):
    return json.loads(subprocess.run([BINARY, *arguments], input=text, capture_output=True, text=True, check=True).stdout)


def differences(want, got, path=""):
    if isinstance(want, dict) and isinstance(got, dict):
        shared = [key for key in want if key in got]
        if shared != [key for key in got if key in want] and not path.endswith(".clientProps"):
            yield path, "order of keys"
        for key in {**want, **got}:
            here = f"{path}.{key}"
            if key not in got:
                yield here, f"missing, was {json.dumps(want[key])[:80]}"
            elif key not in want:
                yield here, f"added {json.dumps(got[key])[:80]}"
            else:
                yield from differences(want[key], got[key], here)
    elif isinstance(want, list) and isinstance(got, list):
        if len(want) != len(got):
            yield path, f"{len(got)} instead of {len(want)}"
        for index, pair in enumerate(zip(want, got)):
            yield from differences(*pair, f"{path}[{index}]")
    elif want != got or isinstance(want, bool) != isinstance(got, bool):
        yield path, f"{json.dumps(got)[:80]} instead of {json.dumps(want)[:80]}"


def compare(file):
    app = str(file.relative_to(DATA).with_suffix(""))
    original = {**json.loads(file.read_text()), "db": {"$adapter": os.environ.get("DATABASE_ADAPTER", "postgres")}}
    want = run("--definition", text=json.dumps(original))
    return app, list(differences(want, run(app, "--definition")))


known, unknown, apps = defaultdict(int), [], 0
with ThreadPoolExecutor() as pool:
    for app, found in pool.map(compare, sorted(DATA.rglob("*.json"))):
        apps += 1
        for path, what in found:
            reason = KNOWN.get(app + path) or KNOWN.get(path.rsplit(".", 1)[-1].split("[")[0])
            if reason:
                known[reason] += 1
            else:
                unknown.append(f"{app}{path}: {what}")
print(f"{apps} apps compared")
for reason, count in known.items():
    print(f"{count} known differences: {reason}")
print(*unknown, sep="\n")
sys.exit(bool(unknown))
