//! Memory is a single .exe with no installer, so Windows search only found the folder it's in. On start
//! it puts itself in the Start menu (with its icon), where search, Pin to Start and Pin to taskbar work.
use eframe::egui::IconData;
use std::path::{Path, PathBuf};

/// Points the Start menu entry at this .exe when there's none yet, when the one it opens is gone, or when
/// this is the main copy (`Memory.exe`). Opening an old `Memory-1.2.3.exe` never takes the entry over.
fn wanted(exe: &Path, link_exists: bool, target: Option<&Path>) -> bool {
    let main = exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Memory.exe"));
    match target {
        Some(t) if link_exists && t.exists() => main && t != exe,
        _ => true,
    }
}

/// A .ico file holding one PNG.
fn ico(icon: &IconData) -> Option<Vec<u8>> {
    let mut image = vec![];
    {
        let mut enc = png::Encoder::new(&mut image, icon.width, icon.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().ok()?.write_image_data(&icon.rgba).ok()?;
    }
    let mut out = vec![0, 0, 1, 0, 1, 0, icon.width as u8, icon.height as u8, 0, 0, 1, 0, 32, 0];
    out.extend((image.len() as u32).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(image);
    Some(out)
}

pub fn add(icon: IconData) {
    if !cfg!(windows) {
        return;
    }
    std::thread::spawn(move || {
        let (Ok(exe), Ok(appdata)) = (std::env::current_exe(), std::env::var("APPDATA")) else { return };
        let link = PathBuf::from(appdata).join("Microsoft\\Windows\\Start Menu\\Programs\\Memory.lnk");
        let data = crate::model::data_dir();
        let note = data.join("startmenu.txt"); // which .exe the entry opens
        let target = std::fs::read_to_string(&note).ok().map(PathBuf::from);
        if !wanted(&exe, link.exists(), target.as_deref()) {
            return;
        }
        let ico_path = data.join("memory.ico");
        if let Some(b) = ico(&icon) {
            let _ = std::fs::write(&ico_path, b);
        }
        // Paths go in through the environment, so no character in them can be read as a command.
        let mut cmd = std::process::Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:MEM_LINK);$s.TargetPath=$env:MEM_EXE;$s.WorkingDirectory=$env:MEM_DIR;$s.IconLocation=$env:MEM_ICO;$s.Description='Notes, lists and calendar';$s.Save()"])
            .env("MEM_LINK", &link)
            .env("MEM_EXE", &exe)
            .env("MEM_DIR", exe.parent().unwrap_or(Path::new("")))
            .env("MEM_ICO", &ico_path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // no console window
        }
        if cmd.status().is_ok_and(|s| s.success()) && link.exists() {
            let _ = std::fs::write(&note, exe.display().to_string());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_copy_owns_the_entry() {
        let dir = std::env::temp_dir().join(format!("memstart-{}", crate::model::uid()));
        std::fs::create_dir_all(&dir).unwrap();
        let (main, old) = (dir.join("Memory.exe"), dir.join("Memory-1.3.1.exe"));
        std::fs::write(&main, "x").unwrap();
        std::fs::write(&old, "x").unwrap();
        assert!(wanted(&old, false, None), "no entry yet");
        assert!(!wanted(&main, true, Some(&main)), "already right");
        assert!(!wanted(&old, true, Some(&main)), "an old copy doesn't take over");
        assert!(wanted(&main, true, Some(&old)), "the main copy does");
        assert!(wanted(&old, true, Some(&dir.join("gone.exe"))), "the entry's exe was deleted");
        let i = ico(&IconData { rgba: vec![255; 64 * 64 * 4], width: 64, height: 64 }).unwrap();
        assert_eq!(&i[22..26], &[0x89, b'P', b'N', b'G']);
    }
}
