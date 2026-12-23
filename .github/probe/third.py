import os
import subprocess
import time
from pathlib import Path

from probe import COLOUR, install, picture, report, root, run, shell

install("xtrace x11-utils weston")
run("trace", prefix=["xtrace", "-n", "-D", ":9", "-o", str(report / "x11trace.txt"), "--"], seconds=12)
shell(
    f"grep -nE 'PutImage|Error' {report}/x11trace.txt | cut -c1-230 | sort -k2 | uniq -c -f1 | head -20;"
    f" grep -nE 'PutImage|Error' {report}/x11trace.txt | cut -c1-230 | head -12;"
    f" grep -nE 'CreateWindow' {report}/x11trace.txt | cut -c1-230",
    "x11trace-short.txt",
)
print((report / "x11trace-short.txt").read_text())
(report / "x11trace.txt").unlink()
server = subprocess.Popen(["Xvfb", ":50", "-screen", "0", "1400x1000x24"], stderr=subprocess.DEVNULL)
print(shell("sleep 1; DISPLAY=:50 xdpyinfo -ext MIT-SHM | tail -n 3"))
server.terminate()

home = Path("/tmp/wayland")
(home / "run").mkdir(parents=True)
(home / "run").chmod(0o700)
(home / "recto").mkdir()
(home / "recto/settings.json").write_text('{"language":"en","appearance":"light","dark-pages":false}')
environment = {**os.environ, "HOME": str(home), "XDG_RUNTIME_DIR": str(home / "run"), "RECTO_HOME": str(home / "recto")}
environment.pop("DISPLAY", None)
weston = subprocess.Popen(
    "weston --backend=headless-backend.so --use-pixman --width=1400 --height=1000 --debug --socket=wayland-9 --idle-time=0",
    shell=True, env=environment, stdout=open(report / "weston.log", "wb"), stderr=subprocess.STDOUT,
)
time.sleep(2)
environment["WAYLAND_DISPLAY"] = "wayland-9"
recto = subprocess.Popen(
    ["/usr/bin/recto", str(root / "packaging/check/coloured page.pdf")],
    env={**environment, "RECTO_LOG": "info"}, stdout=open(report / "wayland.log", "wb"), stderr=subprocess.STDOUT, cwd=home,
)
time.sleep(8)
print(shell(f"cd {home} && weston-screenshooter; ls {home}", environment=environment))
for shot in home.glob("*.png"):
    seen = picture.from_png(shot.read_bytes())
    print(f"wayland: share={seen.share_of(COLOUR):.3f} exit={recto.poll()}")
    seen.write(report / "wayland.png")
recto.kill()
subprocess.run(["pkill", "weston"])
