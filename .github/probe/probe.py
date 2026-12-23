import os
import signal
import subprocess
import sys
import time
from pathlib import Path

root = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(root / "packaging/check"))
import picture

COLOUR = (200, 30, 120)
report = Path(sys.argv[1]).resolve()
report.mkdir(parents=True, exist_ok=True)
display = 70


def shell(command, name=None, seconds=60, environment=None):
    try:
        done = subprocess.run(
            command,
            shell=True,
            env=environment or os.environ,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=seconds,
        )
        text = done.stdout.decode(errors="replace")
    except subprocess.TimeoutExpired as late:
        text = (late.stdout or b"").decode(errors="replace") + "\nTIMEOUT\n"
    if name:
        (report / name).write_text(text)
    return text


def run(name, changes=None, seconds=10, during=None, prefix=None, server=None, command=None):
    global display
    display += 1
    home = Path(f"/tmp/probe-{name}")
    (home / "run").mkdir(parents=True)
    (home / "run").chmod(0o700)
    (home / "recto").mkdir()
    (home / "recto/settings.json").write_text('{"language":"en","appearance":"light","dark-pages":false}')
    xvfb = subprocess.Popen(
        ["Xvfb", f":{display}", "-nolisten", "tcp", "-screen", "0", "1400x1000x24", "-fbdir", str(home)]
        + (server or []),
        stdout=open(report / f"{name}-display.log", "wb"),
        stderr=subprocess.STDOUT,
    )
    while not Path(f"/tmp/.X11-unix/X{display}").exists() or not (home / "Xvfb_screen0").exists():
        time.sleep(0.1)
    environment = {
        **os.environ,
        "HOME": str(home),
        "XDG_RUNTIME_DIR": str(home / "run"),
        "RECTO_HOME": str(home / "recto"),
        "DISPLAY": f":{display}",
        **(changes or {}),
    }
    log = open(report / f"{name}.log", "wb")
    began = time.monotonic()
    recto = subprocess.Popen(
        command or [*(prefix or []), "/usr/bin/recto", str(root / "packaging/check/coloured page.pdf")],
        env=environment,
        stdout=log,
        stderr=log,
        cwd=home,
        start_new_session=True,
    )
    found = None
    share = 0
    while time.monotonic() - began < seconds:
        try:
            seen = picture.from_xwd((home / "Xvfb_screen0").read_bytes())
            share = seen.share_of(COLOUR)
        except Exception as error:
            print("screen", error)
        if share > 0.08:
            found = time.monotonic() - began
            break
        if recto.poll() is not None:
            break
        time.sleep(0.25)
    if during:
        during(recto, environment)
    seen.write(report / f"{name}.png")
    print(f"{name}: seen={found} share={share:.3f} exit={recto.poll()}", flush=True)
    try:
        os.killpg(recto.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass
    recto.wait()
    xvfb.terminate()
    xvfb.wait()
    return found


def install(packages):
    print(shell(
        f"apt-get install --yes --quiet=2 --no-install-recommends {packages} 2>&1 | tail -n 3", seconds=300
    ))
