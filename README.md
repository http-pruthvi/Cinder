# Cinder

A small game engine in Rust, built step by step. Current state: Phase 0 (window, game loop, first triangle).

## Requirements
- Rust (latest stable), installed with rustup
- Windows: Visual Studio Build Tools with "Desktop development with C++" (rustup asks for it)

## Run
    cargo run -p sandbox --release

The first build downloads the libraries, so it takes a few minutes. Press Esc to quit.

## Layout
- `engine/`: the `cinder` library (window, GPU, game loop)
- `sandbox/`: a test program that draws a triangle
