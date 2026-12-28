# Cinder

A small game engine in Rust, built step by step. Current state: Phase 1 (2D renderer: textures, sprite batching, camera).

## Requirements
- Rust (latest stable), installed with rustup
- Windows: Visual Studio Build Tools with "Desktop development with C++" (rustup asks for it)

## Run
    cargo run -p sandbox --release

The first build downloads the libraries, so it takes a few minutes. WASD moves the camera, Q/E zooms, Esc quits. FPS is shown in the window title.

## Layout
- `engine/`: the `cinder` library (window, game loop, 2D renderer)
- `sandbox/`: a test program that draws 10,000 sprites
