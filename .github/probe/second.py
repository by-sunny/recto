from probe import install, report, run, shell

run("errors")
run("info", {"RECTO_LOG": "info"})
run("debug", {"RECTO_LOG": "debug"})
run("info-gl", {"RECTO_LOG": "info", "VK_ICD_FILENAMES": "/nowhere.json", "VK_DRIVER_FILES": "/nowhere.json"})
run("info-none", {
    "RECTO_LOG": "info",
    "VK_ICD_FILENAMES": "/nowhere.json",
    "VK_DRIVER_FILES": "/nowhere.json",
    "__EGL_VENDOR_LIBRARY_FILENAMES": "/nowhere.json",
})
install("vulkan-tools vulkan-validationlayers")
run("validation", {"RECTO_LOG": "info", "VK_INSTANCE_LAYERS": "VK_LAYER_KHRONOS_validation"})
run("cube", seconds=5, command=["vkcube"])
