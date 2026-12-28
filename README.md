# Cinder

A small game engine in Rust, built step by step. Current state: Phase 3 (editor with hierarchy, inspector, gizmos, asset browser and Play/Stop).

## Requirements
- Rust (latest stable), installed with rustup
- Windows: Visual Studio Build Tools with "Desktop development with C++" (rustup asks for it)

## Run
    cargo run -p sandbox --release

The first build downloads the libraries, so it takes a few minutes. Space adds a ball, F5 saves the scene, F9 loads it, WASD moves the camera, Q/E zooms, Esc quits. FPS is shown in the window title.

## Layout
- `engine/`: the `cinder` library (window, game loop, 2D renderer)
- `sandbox/`: a test program that runs a small scene

## Editor
    cargo run -p editor --release

Click to select, drag to move, use the handles to move on one axis (red, green), rotate (blue) or resize (yellow), right-drag to pan, scroll to zoom. Play runs the scene, Stop restores it.
