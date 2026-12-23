#!/usr/bin/env python3
import ctypes
import os
import subprocess
import sys
import tempfile
import time
import winreg
import zipfile
from pathlib import Path

from package import manifest_tool

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "check"))
from shell import Failure, powershell

START = HERE.parent / "check/start.py"
CLASSES = r"Software\Classes"
EXTENSION = rf"{CLASSES}\.pdf"
CHOICE = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice"
CAPABILITIES = r"Software\Recto\Capabilities"
ABOUT = "PDF-Dokumente ansehen, mit Anmerkungen versehen und ausfüllen"
QUIET = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]
IN_THE_MANIFEST = ["longPathAware", "PerMonitorV2", "UTF-8", "Common-Controls", "asInvoker"]


def fail(text):
    sys.exit(f"{'::error::' if 'GITHUB_ACTIONS' in os.environ else 'FAILED: '}{text}")


def say(text):
    print(f"ok: {text}", flush=True)


def value(path, name=""):
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as key:
            return winreg.QueryValueEx(key, name)[0]
    except FileNotFoundError:
        return None


def exists(path):
    try:
        winreg.OpenKey(winreg.HKEY_CURRENT_USER, path).Close()
    except FileNotFoundError:
        return False
    return True


def default_program():
    executable = 2
    length = ctypes.c_uint32(1024)
    text = ctypes.create_unicode_buffer(length.value)
    result = ctypes.windll.shlwapi.AssocQueryStringW(
        0, executable, ".pdf", None, text, ctypes.byref(length)
    )
    return text.value if result == 0 else ""


def defaults():
    return default_program(), value(EXTENSION), value(CHOICE, "ProgId")


def wait_until(what, condition, seconds=60):
    end = time.monotonic() + seconds
    while not condition():
        if time.monotonic() > end:
            fail(what)
        time.sleep(0.5)


def check_details(program, work):
    details = powershell(f"(Get-Item -LiteralPath '{program}').VersionInfo.FileDescription").strip()
    if details != "Recto":
        fail(f"the program calls itself {details!r}")
    manifest = work / "read.manifest"
    subprocess.run(
        [manifest_tool(), "-nologo", f"-inputresource:{program};#1", f"-out:{manifest}"], check=True
    )
    text = manifest.read_text("utf-8")
    missing = [word for word in IN_THE_MANIFEST if word not in text]
    if missing:
        fail(f"the manifest lacks {', '.join(missing)}")
    icons = ctypes.windll.shell32.ExtractIconExW(str(program), -1, None, None, 0)
    if icons != 2:
        fail(f"the program contains {icons} icons instead of 2")
    say("version information, manifest and both icons are in the program")


def start(program, report):
    if subprocess.run([sys.executable, str(START), str(program), str(report)]).returncode:
        fail(f"{program} does not work, see the lines above")


def check_archive(archive, work, report):
    folder = work / "Prüfung mit Leerzeichen"
    with zipfile.ZipFile(archive) as content:
        content.extractall(folder)
    program = next(folder.glob("*/recto.exe"))
    check_details(program, work)
    start(program, report / "zip")


def check_setup(setup, work, report):
    local, roaming = Path(os.environ["LOCALAPPDATA"]), Path(os.environ["APPDATA"])
    program = local / "Programs/Recto/recto.exe"
    entry = roaming / "Microsoft/Windows/Start Menu/Programs/Recto.lnk"
    kept = roaming / "Recto/kept.txt"
    kept.parent.mkdir(exist_ok=True)
    kept.write_text("kept", "utf-8")
    before = defaults()
    print(f"PDF documents open with: {before}")

    log = report / "setup.log"
    subprocess.run([setup, *QUIET, "/LANG=de", f"/LOG={log}"], check=True, timeout=300)
    for path in [program, program.parent / "licences/THIRD-PARTY.txt", entry]:
        if not path.is_file():
            fail(f"not installed: {path}")
    command = f'"{program}" "%1"'
    expected = {
        (rf"{CLASSES}\Recto.Document\shell\open\command", ""): command,
        (rf"{CLASSES}\Applications\recto.exe\shell\open\command", ""): command,
        (rf"{EXTENSION}\OpenWithProgids", "Recto.Document"): "",
        (r"Software\RegisteredApplications", "Recto"): CAPABILITIES,
        (CAPABILITIES, "ApplicationDescription"): ABOUT,
        (rf"{CAPABILITIES}\FileAssociations", ".pdf"): "Recto.Document",
    }
    for (path, name), wanted in expected.items():
        if value(path, name) != wanted:
            fail(f"registry {path} [{name}] is {value(path, name)!r} instead of {wanted!r}")
    after = defaults()
    is_taken = "recto" in after[0].lower() and "recto" not in before[0].lower()
    if is_taken or after[1:] != before[1:] or (before[0] and after != before):
        fail(f"PDF documents opened with {before}, now with {after}")
    say(f"installed for this user, offered under Open with, PDF documents still open with {after}")
    start(program, report / "setup")

    remover = next(program.parent.glob("unins*.exe"))
    subprocess.run([remover, *QUIET], check=True, timeout=300)
    wait_until("the program folder is still there", lambda: not program.parent.exists())
    left = [
        path
        for path in [
            rf"{CLASSES}\Recto.Document",
            rf"{CLASSES}\Applications\recto.exe",
            r"Software\Recto",
            r"Software\Microsoft\Windows\CurrentVersion\App Paths\recto.exe",
        ]
        if exists(path)
    ]
    if value(rf"{EXTENSION}\OpenWithProgids", "Recto.Document") is not None:
        left.append("OpenWithProgids")
    if value(r"Software\RegisteredApplications", "Recto") is not None:
        left.append("RegisteredApplications")
    if entry.exists():
        left.append(str(entry))
    if left:
        fail(f"left after removal: {', '.join(left)}")
    if not kept.is_file():
        fail("a silent removal deleted the settings of the user")
    if defaults() != before:
        fail(f"PDF documents opened with {before}, now with {defaults()}")
    say("removed without a trace, the settings of the user are untouched")


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: check.py PACKAGE_FOLDER REPORT_FOLDER")
    packages, report = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
    report.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
        work = Path(work).resolve()
        try:
            check_archive(next(packages.glob("*.zip")), work, report)
            check_setup(next(packages.glob("*-setup.exe")), work, report)
        except (Failure, OSError, subprocess.SubprocessError) as failure:
            fail(failure)


main()
