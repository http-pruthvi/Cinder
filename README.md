# Cinder

A small game engine in Rust, built step by step. It has a 2D renderer, rapier2d physics, Lua scripts, sound, and an editor with 2D and 3D modes.

![2D editor with the demo level](docs/editor-2d.png)
![3D mode with a textured crate, a cube and a pyramid](docs/editor-3d.png)

## Download (Windows)
Open the latest successful run under the repository's **Actions** tab, download `cinder-windows` (GitHub sign-in needed), unzip it and start `cinder-editor.exe`. The demo level opens by itself: press Play, then collect the coins with the arrow keys and Space.

## Levels
Save each level under its own file name; Save and Load use the asset folder. Tick **Level goal** on an object and enter the next level's file name. The goal works after every object named `Coin…` is collected and the `Player` touches it. Press R during Play to restart the level.

## Animation
Put the frames side by side in one PNG, use it as the sprite's texture, tick **Animation** and set the frame count and speed. It plays during Play and in exported games.

## Text and score
**Add text** places text in the level; tick **Fixed on screen** for a HUD. `{score}` shows the coins collected across levels and `{coins}` the coins left.

## Make and share a game
Build a 2D level in the editor, then press **Export game**. The `export` folder holds the game: zip it and send it. The receiver starts `game.exe`; no editor or install is needed. The camera follows the entity named `Player`, and Esc quits.

Shortcuts: Ctrl+Z undo, Ctrl+Y redo, Ctrl+D duplicate, Delete removes.

## Limits
Physics and scripts work in 2D only. glTF models show base colour and base colour texture only, and need normals.

## Requirements (building from source)
- Rust 1.95 or newer (`rustup update stable`)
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

While playing: tick "Physics body" for gravity and collisions, and "Lua script" to run `editor/assets/player.lua` (arrows move, Space jumps).

## Demo game
    cargo run -p editor --release -- editor/demo.json

Press Play, then use the arrow keys and Space to collect the four coins. On Linux, building needs `libasound2-dev`, `libdbus-1-dev` and `pkg-config`.

## 3D test
    cargo run -p sandbox --release --example three_d

Arrows orbit, Q/E zoom, WASD moves the cube.

In the editor, "Switch to 3D" lets you add cubes and glTF models. Left-drag moves along the ground, right-drag orbits, scroll zooms. Physics and scripts are 2D only.
