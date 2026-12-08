#!/usr/bin/env bash
set -euo pipefail

directory=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
exec python3 - "${directory}" "$@" <<'PY'
import argparse
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
from tempfile import NamedTemporaryFile

directory = Path(sys.argv[1])
parser = argparse.ArgumentParser(
    prog="bobr-config.sh",
    description="Generate files with standalone Nickel.",
    allow_abbrev=False,
)
parser.add_argument("entry", metavar="ENTRY.ncl")
parser.add_argument(
    "--work-dir", metavar="DIR", action="append", default=[], help="Initial profile working directory"
)
args = parser.parse_args(sys.argv[2:])
if len(args.work_dir) > 1:
    parser.error("--work-dir may be specified only once")
if Path(args.entry).suffix != ".ncl":
    parser.error("entry must be a .ncl file")
launch_dir = os.getcwd()
entry = os.path.join(launch_dir, args.entry)
work_dir = os.path.join(launch_dir, args.work_dir[0]) if args.work_dir else launch_dir
profile = Path(entry).with_suffix(".values.ncl")


def literal(text):
    escaped = {'"': '\\"', '\\': '\\\\', '%': '\\%'}
    contents = "".join(
        f"\\x{ord(char):02x}" if ord(char) < 32 else escaped.get(char, char)
        for char in text
    )
    return f'"{contents}"'


def destination(path):
    for ancestor in (path, *path.parents):
        try:
            resolved = ancestor.resolve(strict=True)
        except FileNotFoundError:
            continue
        # Keep the unresolved suffix, including a dangling output symlink.
        for part in path.relative_to(ancestor).parts:
            resolved = resolved.parent if part == ".." else resolved / part
        if resolved.is_dir():
            raise ValueError(f"Destination is a directory: {resolved}")
        return resolved
    raise ValueError(f"Cannot resolve path: {path}")


def nickel(command, expression):
    result = subprocess.run(
        ["nickel", command], input=expression, text=True, stdout=subprocess.PIPE
    )
    if result.returncode:
        sys.exit(result.returncode)
    return result.stdout


def write_files(files):
    staged = {}
    try:
        for path, (content, executable) in files.items():
            path.parent.mkdir(parents=True, exist_ok=True)
            with NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as file:
                staged[path] = Path(file.name)
                file.write(content)
                if executable:
                    fd = file.fileno()
                    mode = stat.S_IMODE(os.fstat(fd).st_mode)
                    os.fchmod(fd, mode | stat.S_IXUSR)
        for path, temporary in staged.items():
            os.replace(temporary, path)
    finally:
        for temporary in staged.values():
            temporary.unlink(missing_ok=True)


try:
    entry_path = Path(entry).resolve(strict=True)
    if not entry_path.is_file():
        raise ValueError(f"Entry is not a file: {entry_path}")
    profile_path = destination(profile)
    if profile_path == entry_path:
        raise ValueError(f"Profile points to the entry file: {profile_path}")

    profile_import = f"(import {literal(str(profile))})"
    source = profile_import if profile.exists() else "{}"
    initial = nickel("eval", f"""
    let profile = {source} in
    let meta = std.record.get_or "meta" {{}} profile in
    let has_work_dir = std.record.has_field "work_dir" meta in
    let has_entry_path = std.record.has_field "entry_path" meta in
    if has_work_dir && has_entry_path then
      null
    else
      profile
      & (if has_work_dir then {{}} else {{ meta.work_dir = {literal(work_dir)} }})
      & (if has_entry_path then {{}} else {{ meta.entry_path = {literal(entry)} }})
    """)
    if initial.strip() != "null":
        write_files({profile_path: (initial, False)})

    outputs = json.loads(nickel("export", f"""
    let runtime = import {literal(str(directory / "runtime.ncl"))} in
    runtime.plan ((import {literal(entry)}).evaluate {profile_import})
    """))
    files = {}
    for output in outputs:
        path = destination(Path(output["path"]))
        if any(path.is_relative_to(other) or other.is_relative_to(path) for other in (entry_path, profile_path, *files)):
            raise ValueError(f"Conflicting destination: {path}")
        files[path] = (output["content"], output["executable"])
    write_files(files)
    for path in files:
        print(f"Wrote {path}")
except (OSError, ValueError) as error:
    sys.exit(str(error))
PY
