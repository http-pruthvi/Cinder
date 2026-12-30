//! Builds a folder that runs the current scene as a game, without the editor.

use std::{fs, io, path::Path};

/// The player is a copy of this program; finding `game.json` beside it starts the game.
pub const GAME_FILE: &str = "game.json";

pub fn export(program: &Path, scene_json: &str, assets: &Path, out: &Path) -> io::Result<()> {
    fs::create_dir_all(out)?;
    let name = if cfg!(windows) { "game.exe" } else { "game" };
    fs::copy(program, out.join(name))?;
    fs::write(out.join(GAME_FILE), scene_json)?;
    copy_folder(assets, &out.join("assets"))
}

fn copy_folder(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_folder(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_writes_the_player_scene_and_assets() {
        let root = std::env::temp_dir().join(format!("cinder-export-{}", std::process::id()));
        fs::create_dir_all(root.join("assets/sounds")).unwrap();
        fs::write(root.join("program"), "exe").unwrap();
        fs::write(root.join("assets/sounds/a.wav"), "wav").unwrap();
        export(&root.join("program"), "[]", &root.join("assets"), &root.join("out")).unwrap();
        assert_eq!(fs::read_to_string(root.join("out").join(GAME_FILE)).unwrap(), "[]");
        assert!(root.join("out/assets/sounds/a.wav").is_file());
        fs::remove_dir_all(root).unwrap();
    }
}
