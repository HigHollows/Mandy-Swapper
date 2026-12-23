// Pas de console en version publiée.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod commands;
mod perf;

fn main() {
    commands::run();
}
