#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod app;
mod appearance;
mod apps;
mod battery;
#[cfg(not(feature = "store"))]
mod benchmark;
mod catalog;
mod checks;
mod cleanup;
mod components;
#[cfg(all(not(feature = "store"), any(test, windows)))]
mod connectivity;
mod dates;
mod diagnostics;
mod disks;
mod distribution;
mod drivers;
mod health;
mod history;
mod model;
mod monitor;
mod packages;
mod preferences;
mod profiles;
mod protocol;
mod release;
mod security;
mod startup;
mod storage;
mod store;
mod support;
#[cfg(all(test, not(feature = "store")))]
mod tests;
#[cfg(not(feature = "store"))]
mod timeline;
mod ui;
mod vendors;
#[cfg(not(feature = "store"))]
mod watch;
#[cfg(windows)]
mod windows;
mod winget;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Privacy,
    Support,
    Defender,
    Reports,
    Downloads,
    NvidiaLicense,
    IntelLicense,
    EventViewer,
    DeviceManager,
    Reliability,
}

#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    // Nothing in the Store entry point accepts worker arguments, even if
    // somebody invokes the executable directly instead of using Start.
    if store::ENABLED && !args.is_empty() {
        std::process::exit(2);
    }
    if let Err(e) = windows::setup() {
        windows::show_error(&e);
        return;
    }
    if matches!(args.as_slice(), [flag] if flag == "--relaunch-after-setup") {
        // Invoked only by the installer. Never start the desktop in its
        // elevated process, nor accept any launch path from the command line.
        std::process::exit(if windows::relaunch().is_ok() { 0 } else { 1 });
    }
    if !args.is_empty() {
        std::process::exit(if windows::worker(&args).is_ok() { 0 } else { 1 });
    }
    let _lock = match windows::single_instance() {
        Ok(lock) => lock,
        Err(e) => {
            windows::show_error(&e);
            return;
        }
    };
    if let Err(e) = app::run() {
        windows::show_error(&e.to_string());
    }
}

#[cfg(not(windows))]
fn main() -> iced::Result {
    app::run()
}
