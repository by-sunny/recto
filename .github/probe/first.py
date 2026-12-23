import os
import subprocess

from probe import install, report, run, shell

NO_VULKAN = {"VK_ICD_FILENAMES": "/nowhere.json", "VK_DRIVER_FILES": "/nowhere.json"}
NO_EGL = {"__EGL_VENDOR_LIBRARY_FILENAMES": "/nowhere.json"}


def where(recto, environment):
    shell("xwininfo -root -tree", f"windows-{recto.pid}.txt", 20, environment)
    shell(f"cat /proc/{recto.pid}/maps | awk '{{print $6}}' | grep '\\.so' | sort -u", f"libraries-{recto.pid}.txt")
    shell(
        f"gdb -p {recto.pid} -batch -nx -ex 'set pagination off' -ex 'set debuginfod enabled on'"
        " -ex 'info threads' -ex 'thread apply all backtrace 25'",
        f"stacks-{recto.pid}.txt",
        240,
    )


run("baseline")
shell("dpkg-query -W | grep -iE 'mesa|vulkan|egl|libgl|xcb|xvfb|xserver|xkb|x11|llvm'", "packages.txt")
run("without-vulkan", NO_VULKAN)
run("without-egl", NO_EGL)
run("without-both", {**NO_VULKAN, **NO_EGL})
run("loader-says", {"VK_LOADER_DEBUG": "all", "EGL_LOG_LEVEL": "debug", "LIBGL_DEBUG": "verbose"})
run("immediate", {"MESA_VK_WSI_PRESENT_MODE": "immediate"})
run("mailbox", {"MESA_VK_WSI_PRESENT_MODE": "mailbox"})
run("without-shm", server=["-extension", "MIT-SHM"])
run("one-thread", {"LP_NUM_THREADS": "1"})
install("vulkan-tools mesa-utils mesa-utils-extra gdb strace x11-utils libdebuginfod1 ca-certificates")
os.environ["DEBUGINFOD_URLS"] = (
    "https://debuginfod.debian.net" if "debian" in str(report) else "https://debuginfod.ubuntu.com"
)
server = subprocess.Popen(["Xvfb", ":50", "-screen", "0", "1400x1000x24"], stderr=subprocess.DEVNULL)
shell("sleep 1; DISPLAY=:50 vulkaninfo --summary", "vulkan-summary.txt")
shell("DISPLAY=:50 vulkaninfo", "vulkan.txt")
shell("DISPLAY=:50 eglinfo", "egl.txt")
shell("DISPLAY=:50 xdpyinfo", "display.txt")
server.terminate()
run("stacks", during=where, seconds=6)
run("strace", prefix=["strace", "-f", "-tt", "-s", "200", "-o", str(report / "strace.txt")], seconds=12)
