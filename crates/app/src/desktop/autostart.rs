//! "Open at login": a per-user login item that starts Freyr hidden in the tray.
//! Windows uses the HKCU Run key, macOS a LaunchAgent, Linux an XDG autostart entry.

use super::BACKGROUND_ARG;

pub fn supported() -> bool {
    cfg!(any(windows, target_os = "macos", target_os = "linux"))
}

pub fn set(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_string_lossy().to_string();
    imp::set(enabled, &exe)
}

#[cfg(windows)]
mod imp {
    use super::super::registry;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

    pub fn set(enabled: bool, exe: &str) -> Result<(), String> {
        if enabled {
            registry::set_string(RUN, "Freyr", &format!("\"{exe}\" {}", super::BACKGROUND_ARG))
        } else {
            registry::delete_value(RUN, "Freyr")
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    pub fn set(enabled: bool, exe: &str) -> Result<(), String> {
        let dir = dirs::home_dir().ok_or("no home folder")?.join("Library/LaunchAgents");
        let path = dir.join("dev.freyr.plist");
        if !enabled {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>dev.freyr</string>
  <key>ProgramArguments</key><array><string>{}</string><string>{}</string></array>
  <key>RunAtLoad</key><true/>
</dict></plist>
"#,
            esc(exe),
            super::BACKGROUND_ARG
        );
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, plist).map_err(|e| e.to_string())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    pub fn set(enabled: bool, exe: &str) -> Result<(), String> {
        let dir = dirs::config_dir().ok_or("no config folder")?.join("autostart");
        let path = dir.join("freyr.desktop");
        if !enabled {
            return match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            };
        }
        // Desktop Entry Exec quoting: wrap in double quotes, escape \ " ` $.
        let quoted: String = exe
            .chars()
            .flat_map(|c| match c {
                '\\' | '"' | '`' | '$' => vec!['\\', c],
                c => vec![c],
            })
            .collect();
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=Freyr\nExec=\"{quoted}\" {}\nX-GNOME-Autostart-enabled=true\n",
            super::BACKGROUND_ARG
        );
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, entry).map_err(|e| e.to_string())
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    pub fn set(_: bool, _: &str) -> Result<(), String> {
        Err("not supported on this platform".into())
    }
}
