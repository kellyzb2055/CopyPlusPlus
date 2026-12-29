#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg_attr(not(windows), allow(dead_code))]
mod config;
mod text;
#[cfg_attr(not(windows), allow(dead_code))]
mod translate;

#[cfg(windows)]
mod win32;

fn main() {
    #[cfg(windows)]
    {
        win32::run();
    }
    #[cfg(not(windows))]
    {
        eprintln!("CopyPlusPlus GUI only targets Windows (build with --target x86_64-pc-windows-gnu).");
    }
}
