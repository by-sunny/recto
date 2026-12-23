#!/usr/bin/env python3
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import picture
from shell import Failure, powershell

HERE = Path(__file__).resolve().parent
COLOURED = HERE / "coloured page.pdf"
SCANNED = HERE / "scanned page.pdf"
DRAWING = "--recto-draw-pages"
READING = "--recto-read-text"
SETTINGS = {"language": "en", "appearance": "light", "dark-pages": False}
FIRST_PAGE = (200, 30, 120)
SECOND_PAGE = (20, 140, 90)
VISIBLE = {FIRST_PAGE: 0.08, SECOND_PAGE: 0.02}
GONE = 0.01
SCREEN = (1400, 1000)
PRIVATE = [
    "DBUS_SESSION_BUS_ADDRESS",
    "DESKTOP_STARTUP_ID",
    "WAYLAND_DISPLAY",
    "WAYLAND_SOCKET",
    "XAUTHORITY",
    "XDG_ACTIVATION_TOKEN",
]


def wait_for(what, seconds, look):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = look()
        if found:
            return found
        time.sleep(0.2)
    raise Failure(f"{what}: not within {seconds} seconds")




class Linux:
    def __init__(self, program, home, report):
        self.command = [str(Path(shutil.which(program) or program).resolve())]
        self.home = home
        self.report = report
        self.environment = {
            key: value for key, value in os.environ.items() if key not in PRIVATE
        }
        self.environment["HOME"] = str(home)
        for name in ["CONFIG", "STATE", "DATA", "CACHE"]:
            self.environment[f"XDG_{name}_HOME"] = str(home / name.lower())
        runtime = home / "run"
        runtime.mkdir(mode=0o700)
        self.environment["XDG_RUNTIME_DIR"] = str(runtime)
        self.environment["RECTO_HOME"] = str(home / "recto")
        self.display = None

    def begin(self):
        number = int(os.environ.get("CHECK_DISPLAY", "60"))
        while Path(f"/tmp/.X11-unix/X{number}").exists() or Path(f"/tmp/.X{number}-lock").exists():
            number += 1
        width, height = SCREEN
        log = open(self.report / "display.log", "wb")
        self.display = subprocess.Popen(
            [os.environ.get("XVFB", "Xvfb"), f":{number}", "-nolisten", "tcp"]
            + ["-screen", "0", f"{width}x{height}x24", "-fbdir", str(self.home)],
            stdout=log,
            stderr=log,
        )
        needed = [Path(f"/tmp/.X11-unix/X{number}"), self.home / "Xvfb_screen0"]
        wait_for("the virtual display", 20, lambda: all(path.exists() for path in needed))
        self.environment["DISPLAY"] = f":{number}"

    def start(self, document, log):
        with open(self.report / log, "wb") as output:
            return subprocess.Popen(
                [*self.command, str(document)],
                env=self.environment,
                stdout=output,
                stderr=output,
                cwd=self.home,
            )

    def processes(self):
        mark = f"RECTO_HOME={self.environment['RECTO_HOME']}".encode()
        found = {}
        for folder in Path("/proc").iterdir():
            if not folder.name.isdigit():
                continue
            try:
                if mark not in (folder / "environ").read_bytes().split(b"\0"):
                    continue
                line = (folder / "cmdline").read_bytes().decode(errors="replace").split("\0")
                program = os.readlink(folder / "exe")
            except OSError:
                continue
            if Path(program).name == "recto":
                found[int(folder.name)] = (program, line)
        return found

    def screen(self):
        return picture.from_xwd((self.home / "Xvfb_screen0").read_bytes())

    def close(self, number):
        os.kill(number, signal.SIGTERM)

    def evidence(self):
        pass

    def end(self):
        for number in self.processes():
            os.kill(number, signal.SIGKILL)
        if self.display:
            self.display.terminate()
            self.display.wait()


class Mac:
    def __init__(self, program, home, report):
        self.bundle = Path(program).resolve()
        self.home = home
        self.report = report
        self.began = time.time()

    def begin(self):
        pass

    def start(self, document, log):
        output = self.report / log
        options = ["--env", f"RECTO_HOME={self.home / 'recto'}"]
        options += ["--stdout", str(output), "--stderr", str(output)]
        return subprocess.Popen(["open", "-a", str(self.bundle), *options, str(document)])

    def processes(self):
        lines = subprocess.run(
            ["ps", "-axww", "-o", "pid=,command="], capture_output=True, text=True
        ).stdout.splitlines()
        program = str(self.bundle / "Contents/MacOS/recto")
        found = {}
        for line in lines:
            number, _, command = line.strip().partition(" ")
            if command.strip().startswith(program):
                found[int(number)] = (program, command.strip()[len(program) :].split())
        return found

    def screen(self):
        whole, small = self.home / "screen.png", self.home / "small.png"
        subprocess.run(["screencapture", "-x", str(whole)], check=True, timeout=30)
        shutil.copy(whole, self.report / "screen.png")
        subprocess.run(
            ["sips", "-Z", "480", str(whole), "--out", str(small)],
            check=True,
            capture_output=True,
        )
        return picture.from_png(small.read_bytes())

    def close(self, number):
        os.kill(number, signal.SIGTERM)

    def evidence(self):
        reports = Path.home() / "Library/Logs/DiagnosticReports"
        for path in reports.glob("recto*"):
            if path.stat().st_mtime >= self.began:
                shutil.copy(path, self.report)
        with open(self.report / "direct-start.log", "wb") as output:
            direct = subprocess.Popen(
                [str(self.bundle / "Contents/MacOS/recto"), str(COLOURED)],
                env={**os.environ, "RECTO_HOME": str(self.home / "direct")},
                stdout=output,
                stderr=output,
            )
            time.sleep(8)
            subprocess.run(["screencapture", "-x", str(self.report / "direct-start.png")])
            output.write(f"\nexit code after 8 seconds: {direct.poll()}\n".encode())
            direct.kill()

    def end(self):
        for number in self.processes():
            os.kill(number, signal.SIGKILL)


class Windows:
    def __init__(self, program, home, report):
        self.program = str(Path(program).resolve())
        self.home = home
        self.report = report
        self.environment = {**os.environ, "RECTO_HOME": str(home / "recto")}

    def begin(self):
        pass

    def start(self, document, log):
        with open(self.report / log, "wb") as output:
            return subprocess.Popen(
                [self.program, str(document)],
                env=self.environment,
                stdout=output,
                stderr=output,
                cwd=self.home,
            )

    def processes(self):
        text = powershell(
            "ConvertTo-Json -Compress @(Get-CimInstance Win32_Process -Filter \"Name='recto.exe'\""
            " | Select-Object ProcessId, ExecutablePath, CommandLine)"
        )
        found = {}
        for entry in json.loads(text or "[]"):
            program = entry["ExecutablePath"] or ""
            if program.lower() == self.program.lower():
                found[entry["ProcessId"]] = (program, (entry["CommandLine"] or "").split())
        return found

    def screen(self):
        whole, small = self.report / "screen.png", self.home / "small.png"
        powershell(
            "Add-Type -AssemblyName System.Drawing, System.Windows.Forms;"
            "$area = [Windows.Forms.SystemInformation]::VirtualScreen;"
            "$whole = New-Object Drawing.Bitmap $area.Width, $area.Height;"
            "$canvas = [Drawing.Graphics]::FromImage($whole);"
            "$canvas.CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size);"
            f"$whole.Save('{whole}', [Drawing.Imaging.ImageFormat]::Png);"
            "$height = [int](480 * $area.Height / $area.Width);"
            "$small = New-Object Drawing.Bitmap $whole, 480, $height;"
            f"$small.Save('{small}', [Drawing.Imaging.ImageFormat]::Png)"
        )
        return picture.from_png(small.read_bytes())

    def close(self, number):
        subprocess.run(["taskkill", "/PID", str(number)], check=True, capture_output=True)

    def evidence(self):
        script = (
            "Get-WinEvent -FilterHashtable @{LogName='Application'; Level=2;"
            " StartTime=(Get-Date).AddMinutes(-10)} -ErrorAction SilentlyContinue"
            " | Format-List TimeCreated, ProviderName, Message; exit 0"
        )
        (self.report / "events.txt").write_text(powershell(script), "utf-8")

    def end(self):
        for number in self.processes():
            subprocess.run(["taskkill", "/F", "/PID", str(number)], capture_output=True)


DESK = {"linux": Linux, "darwin": Mac, "win32": Windows}[sys.platform]


class Check:
    def __init__(self, desk, home, report):
        self.desk = desk
        self.home = home
        self.report = report
        self.last = None
        self.before = {}

    def say(self, text):
        print(f"ok: {text}", flush=True)

    def main_process(self):
        for number, (program, line) in self.desk.processes().items():
            if DRAWING not in line and READING not in line:
                return number, program
        return None

    def helper(self, argument):
        for program, line in self.desk.processes().values():
            if argument in line:
                return program
        return None

    def share(self, colour):
        self.last = self.desk.screen()
        return self.last.share_of(colour) - self.before.get(colour, 0)

    def shows(self, colour):
        return self.share(colour) > VISIBLE[colour]

    def keep(self, name):
        self.last.write(self.report / name)

    def opens_a_document(self):
        self.before = {colour: self.share(colour) for colour in VISIBLE}
        began = time.monotonic()
        self.desk.start(COLOURED, "program.log")
        number, program = wait_for("the program runs", 30, self.main_process)
        self.say(f"the program runs: {program}")
        helper = wait_for("the helper process for drawing runs", 30, lambda: self.helper(DRAWING))
        if helper != program:
            raise Failure(f"the helper process is another program: {helper}")
        self.say("its helper process for drawing runs from the same file")
        wait_for("the page is on the screen", 60, lambda: self.shows(FIRST_PAGE))
        self.keep("1-coloured-page.png")
        self.say(f"the page is on the screen, {time.monotonic() - began:.1f} s after the start")
        return number

    def hands_over(self, number):
        second = self.desk.start(SCANNED, "second-start.log")
        try:
            code = second.wait(20)
        except subprocess.TimeoutExpired:
            raise Failure("the second start did not hand its document over") from None
        if code:
            raise Failure(f"the second start ended with code {code}")
        wait_for("the second document is on the screen", 30, lambda: self.shows(SECOND_PAGE))
        if self.last.share_of(FIRST_PAGE) - self.before[FIRST_PAGE] > GONE:
            raise Failure("both documents are on the screen, so there are two windows")
        now = self.main_process()
        if not now or now[0] != number:
            raise Failure(f"the second document is shown by another process: {now}")
        self.keep("2-handed-over.png")
        self.say("a second start hands its document to the running window")

    def reads_a_scan(self):
        folder = self.home / "recto/recognized-text"
        wait_for("recognised text of the scan", 180, lambda: any(folder.glob("*.page")))
        self.share(SECOND_PAGE)
        self.keep("3-scanned-page.png")
        self.say("the text of a scanned page is recognised with the built-in models")

    def leaves_nothing(self, number):
        self.desk.close(number)
        wait_for("every process has ended", 20, lambda: not self.desk.processes())
        self.say("the program and its helper processes end together")

    def run(self):
        number = self.opens_a_document()
        self.hands_over(number)
        if os.environ.get("CHECK_WITHOUT_RECOGNITION") != "1":
            self.reads_a_scan()
        self.leaves_nothing(number)


def main():
    if len(sys.argv) != 3:
        sys.exit("usage: start.py PROGRAM REPORT_FOLDER")
    report = Path(sys.argv[2]).resolve()
    report.mkdir(parents=True, exist_ok=True)
    home = Path(tempfile.mkdtemp(prefix="recto-", dir="/tmp" if os.name == "posix" else None))
    home = home.resolve()
    (home / "recto").mkdir()
    (home / "recto/settings.json").write_text(json.dumps(SETTINGS), "utf-8")
    desk = DESK(sys.argv[1], home, report)
    check = Check(desk, home, report)
    try:
        desk.begin()
        check.run()
    except (Failure, OSError, subprocess.SubprocessError) as failure:
        print(f"{'::error::' if 'GITHUB_ACTIONS' in os.environ else 'FAILED: '}{failure}")
        if check.last:
            check.keep("failed.png")
        try:
            for number, (program, line) in desk.processes().items():
                print(f"running: {number} {program} {' '.join(line)}")
            desk.evidence()
        except (Failure, OSError, subprocess.SubprocessError) as another:
            print(f"collecting the evidence failed too: {another}")
        for log in sorted(report.glob("*.log")):
            lines = log.read_text("utf-8", "replace").splitlines()[-20:]
            print("\n".join([f"last lines of {log.name}:", *lines]))
        sys.exit(1)
    finally:
        desk.end()
        shutil.rmtree(home, ignore_errors=True)


main()
