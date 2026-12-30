#![windows_subsystem = "windows"]

mod common;
mod graphics;
mod modules;
mod ui;
mod utility;
mod window;

use windows::{
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    core::{HSTRING, w},
};

fn main() {
    if let Err(error) = window::run() {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(format!("{error:#}")),
                w!("Grass Client"),
                MB_ICONERROR,
            );
        }
    }
}
