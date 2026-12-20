//! New-mail sounds, using the platform's own sound themes (no audio stack bundled).

use mail_store::NotificationSound;

/// Plays the chosen sound without blocking the caller.
pub fn play(choice: NotificationSound) {
    std::thread::spawn(move || imp::play(choice));
}

#[cfg(windows)]
mod imp {
    use super::NotificationSound;
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};

    fn alias(name: &str) -> bool {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: a valid NUL-terminated alias name; no module handle needed.
        unsafe { PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT) != 0 }
    }

    pub fn play(choice: NotificationSound) {
        let first = match choice {
            NotificationSound::Mail => "Notification.Mail",
            NotificationSound::Notify => "Notification.Default",
            NotificationSound::Chime => "SystemAsterisk",
        };
        if !alias(first) {
            alias("MailBeep");
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::NotificationSound;

    pub fn play(choice: NotificationSound) {
        let name = match choice {
            NotificationSound::Mail => "Glass",
            NotificationSound::Notify => "Ping",
            NotificationSound::Chime => "Tink",
        };
        let _ = std::process::Command::new("afplay")
            .arg(format!("/System/Library/Sounds/{name}.aiff"))
            .status();
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::NotificationSound;

    pub fn play(choice: NotificationSound) {
        let (id, file) = match choice {
            NotificationSound::Mail => ("message-new-email", "message-new-instant.oga"),
            NotificationSound::Notify => ("dialog-information", "dialog-information.oga"),
            NotificationSound::Chime => ("bell", "bell.oga"),
        };
        let played = std::process::Command::new("canberra-gtk-play")
            .args(["-i", id])
            .status()
            .is_ok_and(|s| s.success());
        if !played {
            let _ = std::process::Command::new("paplay")
                .arg(format!("/usr/share/sounds/freedesktop/stereo/{file}"))
                .status();
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    pub fn play(_: super::NotificationSound) {}
}
