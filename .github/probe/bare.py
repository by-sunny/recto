from probe import report, run, shell

shell("dpkg-query -W | grep -iE 'mesa|vulkan|egl|libgl'", "packages.txt")
print((report / "packages.txt").read_text())
run("bare", {"RECTO_LOG": "warn"})
print((report / "bare.log").read_text()[-1500:])
