#!/usr/bin/env python3
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

from program import Program

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
PROGRAMS = Path(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"))


def run(*command):
    print("+", *command, flush=True)
    subprocess.run([str(part) for part in command], check=True)


def version():
    text = (ROOT / "Cargo.toml").read_text("utf-8")
    return re.search(r'^version = "([0-9.]+)"$', text, re.MULTILINE).group(1)


def manifest_tool():
    tools = sorted((PROGRAMS / "Windows Kits/10/bin").glob("10.*/x64/mt.exe"))
    if not tools:
        sys.exit("FAILED: mt.exe of the Windows SDK is missing")
    return tools[-1]


def check_program(path):
    program = Program(path)
    print("libraries:", *program.libraries())
    if missing := program.missing_libraries():
        sys.exit(f"FAILED: not part of Windows: {', '.join(missing)}")
    if not program.is_windowed():
        sys.exit("FAILED: the program opens a console window")


def put_manifest(program, folder, number):
    text = (HERE / "recto.manifest").read_text("utf-8").replace("@VERSION@", number)
    manifest = folder / "recto.manifest"
    manifest.write_text(text, "utf-8")
    run(manifest_tool(), "-nologo", "-manifest", manifest, f"-outputresource:{program};#1")


def pack(folder, target):
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in sorted(folder.rglob("*")):
            if path.is_file():
                archive.write(path, Path(folder.name) / path.relative_to(folder))
    print(target)


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: package.py PROGRAM OUTPUT_FOLDER")
    output = Path(sys.argv[2]).resolve()
    output.mkdir(parents=True, exist_ok=True)
    number = version()
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        files = work / f"Recto-{number}-windows-x86_64"
        files.mkdir()
        program = files / "recto.exe"
        shutil.copy(sys.argv[1], program)
        check_program(program)
        put_manifest(program, work, number)
        run(sys.executable, ROOT / "packaging/licences.py", files / "licences")
        run(
            PROGRAMS / "Inno Setup 6/ISCC.exe",
            "/Qp",
            f"/DVersion={number}",
            f"/DFiles={files}",
            f"/O{output}",
            HERE / "recto.iss",
        )
        shutil.copy(HERE / "INSTALL.txt", files / "INSTALL.txt")
        pack(files, output / f"{files.name}.zip")


if __name__ == "__main__":
    main()
