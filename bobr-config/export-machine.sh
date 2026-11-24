#!/usr/bin/env bash
set -euo pipefail

directory=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
exec python3 - "${directory}" "$@" <<'PY'
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile

directory = Path(sys.argv[1])
parser = argparse.ArgumentParser(description="Generate files with standalone Nickel.")
parser.add_argument("entry", nargs="?", default=directory / "machine.ncl", type=Path)
entry = parser.parse_args(sys.argv[2:]).entry.absolute()
if entry.suffix != ".ncl":
    parser.error("entry must be a .ncl file")
profile = entry.with_suffix(".values.toml")


def literal(text):
    escaped = {'"': '\\"', '\\': '\\\\', '%': '\\%'}
    contents = "".join(
        f"\\x{ord(char):02x}" if ord(char) < 32 else escaped.get(char, char)
        for char in text
    )
    return f'"{contents}"'


defaults = json.dumps({"work_dir": str(Path.cwd()), "entry_path": str(entry)})
try:
    source = f"(import {literal(str(profile))} as 'Toml)" if profile.exists() else "{}"
    expression = f"""
    let runtime = import {literal(str(directory / "runtime.ncl"))} in
    let definitions = runtime.with_defaults (std.deserialize 'Json {literal(defaults)}) {source} in
    runtime.plan ((import {literal(str(entry))}).evaluate definitions)
    """
    result = subprocess.run(["nickel", "export"], input=expression, text=True, stdout=subprocess.PIPE)
    if result.returncode:
        sys.exit(result.returncode)
    plan = json.loads(result.stdout)
    files = {}
    protected = [entry.resolve(), profile.resolve()]
    for output in plan["files"]:
        if not output["path"]:
            raise ValueError("Output path is empty")
        path = (Path(plan["work_dir"]) / output["path"]).resolve()
        if any(path.is_relative_to(other) or other.is_relative_to(path) for other in (*protected, *files)):
            raise ValueError(f"Conflicting destination: {path}")
        if path.is_dir():
            raise ValueError(f"Destination is a directory: {path}")
        files[path] = output["content"]
    staged = {}
    try:
        for path, content in files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            with NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as file:
                staged[path] = Path(file.name)
                file.write(content)
        for path, temporary in staged.items():
            os.replace(temporary, path)
            print(f"Wrote {path}")
    finally:
        for temporary in staged.values():
            temporary.unlink(missing_ok=True)
except (OSError, ValueError) as error:
    sys.exit(str(error))
PY
