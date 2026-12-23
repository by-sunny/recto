import os

from probe import install, report, run, shell

NOTHING = {
    "VK_ICD_FILENAMES": "/nowhere.json",
    "VK_DRIVER_FILES": "/nowhere.json",
    "__EGL_VENDOR_LIBRARY_FILENAMES": "/nowhere.json",
}


def look(recto, environment):
    print(shell("ps -eo pid,ppid,stat,comm,args | grep -i recto | grep -v grep"))
    print(shell(f"tr '\\0' '\\n' < /proc/{recto.pid}/environ | grep VK_; tr '\\0' ' ' < /proc/{recto.pid}/cmdline"))


run("fixed", during=look)
run("info", {"RECTO_LOG": "info"})
run("nothing", NOTHING)
install("dbus dbus-daemon procps")
run("nothing-bus", NOTHING, prefix=[
    "dbus-run-session", "--", "sh", "-c",
    f'dbus-monitor > {report}/bus.txt & sleep 1; "$@"; echo "exit code $?"', "sh",
])
print(shell(f"cat {report}/nothing-bus.log; grep -A12 'member=Notify' {report}/bus.txt"))
