//! Platform-independent checks of the production scheduler and private-store seam.
//! Run the full Aster crate on Windows for the real DPAPI and Tauri paths.
#![cfg(all(test, not(windows)))]
#![allow(dead_code)]

#[path = "../../../../src-tauri/src/private_store.rs"]
mod private_store;
#[path = "../../../../src-tauri/src/scheduled_tasks.rs"]
mod scheduled_tasks;
