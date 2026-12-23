use gpui::{App, GpuSpecs, Window};

const SOFTWARE_VULKAN: &str = "llvmpipe";
const FIRST_MESA_THAT_SHOWS_IT: [u32; 3] = [24, 0, 2];

pub fn avoid_an_invisible_window(window: &Window, cx: &App) {
    let is_invisible = cx.compositor_name() == "X11"
        && window
            .gpu_specs()
            .is_some_and(|specs| draws_in_vain(&specs));
    if is_invisible {
        start_again_without_vulkan();
    }
}

fn draws_in_vain(specs: &GpuSpecs) -> bool {
    specs.driver_name == SOFTWARE_VULKAN
        && mesa_version(&specs.driver_info)
            .is_some_and(|version| version < FIRST_MESA_THAT_SHOWS_IT)
}

fn mesa_version(information: &str) -> Option<[u32; 3]> {
    let (_, version) = information.split_once("Mesa ")?;
    let mut numbers = version
        .split(|letter: char| !letter.is_ascii_digit())
        .map_while(|number| number.parse().ok());
    Some([
        numbers.next()?,
        numbers.next()?,
        numbers.next().unwrap_or(0),
    ])
}

#[cfg(target_os = "linux")]
fn start_again_without_vulkan() {
    use std::os::unix::process::CommandExt;
    const LISTS_OF_DRIVERS: [&str; 2] = ["VK_DRIVER_FILES", "VK_ICD_FILENAMES"];
    const NONE: &str = "/nonexistent";

    if LISTS_OF_DRIVERS
        .iter()
        .all(|list| std::env::var_os(list).is_some_and(|files| files == NONE))
    {
        return;
    }
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let mut arguments = std::env::args_os();
    let mut again = std::process::Command::new(program);
    if let Some(name) = arguments.next() {
        again.arg0(name);
    }
    again
        .args(arguments)
        .envs(LISTS_OF_DRIVERS.map(|list| (list, NONE)));
    let error = again.exec();
    eprintln!("recto: {error}");
}

#[cfg(not(target_os = "linux"))]
fn start_again_without_vulkan() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn specs(driver: &str, information: &str) -> GpuSpecs {
        GpuSpecs {
            is_software_emulated: true,
            device_name: "llvmpipe (LLVM 15.0.6, 256 bits)".into(),
            driver_name: driver.into(),
            driver_info: information.into(),
        }
    }

    #[test]
    fn software_vulkan_of_old_systems_is_avoided() {
        for old in [
            "Mesa 22.3.6 (LLVM 15.0.6)",
            "Mesa 23.2.1-1ubuntu3.1~22.04.4 (LLVM 15.0.7)",
            "Mesa 24.0.1 (LLVM 17.0.6)",
        ] {
            assert!(draws_in_vain(&specs("llvmpipe", old)), "{old}");
        }
    }

    #[test]
    fn every_other_driver_is_kept() {
        for (driver, information) in [
            ("llvmpipe", "Mesa 24.0.2 (LLVM 17.0.6)"),
            ("llvmpipe", "Mesa 24.1 (LLVM 17.0.6)"),
            ("llvmpipe", "Mesa 25.2.8-0ubuntu0.24.04.5 (LLVM 20.1.2)"),
            ("llvmpipe", ""),
            ("radv", "Mesa 22.3.6"),
            ("Intel open-source Mesa driver", "Mesa 22.3.6"),
            ("", "4.5 (Core Profile) Mesa 22.3.6"),
            ("NVIDIA", "535.247.01"),
        ] {
            assert!(!draws_in_vain(&specs(driver, information)), "{driver}");
        }
    }
}
