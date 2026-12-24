#![cfg_attr(all(test, not(target_os = "android")), allow(dead_code))]
#[cfg(target_os = "android")]
mod app;
#[cfg(any(test, target_os = "android"))]
mod bench;
#[cfg(target_os = "android")]
mod controls;
#[cfg(target_os = "android")]
mod gpu;
#[cfg(any(test, target_os = "android"))]
mod mesh;
#[cfg(any(test, target_os = "android"))]
mod metrics;
#[cfg(target_os = "android")]
mod platform;
#[cfg(any(test, target_os = "android"))]
mod ui;
#[cfg(any(test, target_os = "android"))]
mod view;

#[cfg(test)]
mod tests;
