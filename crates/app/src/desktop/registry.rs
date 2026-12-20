//! Minimal per-user (HKCU) registry helpers.

use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ,
    },
};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Sets a string value under `HKCU\{subkey}`, creating the key if needed.
pub fn set_string(subkey: &str, name: &str, value: &str) -> Result<(), String> {
    let (subkey, name, value) = (wide(subkey), wide(name), wide(value));
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: all pointers are valid, NUL-terminated wide strings or out-params
    // that live for the duration of the calls; the key is closed below.
    unsafe {
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(format!("registry error {status}"));
        }
        let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
        let status = RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32);
        RegCloseKey(key);
        if status != ERROR_SUCCESS {
            return Err(format!("registry error {status}"));
        }
    }
    Ok(())
}

/// Removes a value under `HKCU\{subkey}`; a missing value is not an error.
pub fn delete_value(subkey: &str, name: &str) -> Result<(), String> {
    let (subkey, name) = (wide(subkey), wide(name));
    // SAFETY: valid NUL-terminated wide strings.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey.as_ptr(), name.as_ptr()) };
    // 2 = ERROR_FILE_NOT_FOUND: nothing to delete.
    if status == ERROR_SUCCESS || status == 2 {
        Ok(())
    } else {
        Err(format!("registry error {status}"))
    }
}
