# Cinder

A small game engine in Rust, built step by step. Current state: Phase 2 (entities, components, scene save/load) on top of the 2D renderer.

## Requirements
- Rust (latest stable), installed with rustup
- Windows: Visual Studio Build Tools with "Desktop development with C++" (rustup asks for it)

## Run
    cargo run -p sandbox --release

The first build downloads the libraries, so it takes a few minutes. Space adds a ball, F5 saves the scene, F9 loads it, WASD moves the camera, Q/E zooms, Esc quits. FPS is shown in the window title.

## Layout
- `engine/`: the `cinder` library (window, game loop, 2D renderer)
- `sandbox/`: a test program that runs a small scene
