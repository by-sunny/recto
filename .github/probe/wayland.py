from probe import install, report, root, run, shell

install("weston")
page = root / "packaging/check/coloured page.pdf"
script = f'''
weston --backend=x11-backend.so --use-pixman --width=1400 --height=1000 --socket=wayland-9 --idle-time=0 \
    > {report}/weston.log 2>&1 &
sleep 3
unset DISPLAY
WAYLAND_DISPLAY=wayland-9 RECTO_LOG=info exec /usr/bin/recto "{page}"
'''
run("wayland", seconds=20, command=["sh", "-c", script])
print((report / "wayland.log").read_text()[-2500:])
print(shell(f"tail -n 5 {report}/weston.log"))
