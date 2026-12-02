/// Security hardening utilities:
/// - Strict identifier validation against path traversal
/// - Native Windows DPAPI token encryption (zero external crates)
/// - Native Windows working-set RAM trimming when launcher is hidden

/// Validates that a profile or folder identifier contains no path traversal characters.
pub fn validate_safe_id(id: &str) -> Result<&str, String> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("Identificador inválido o demasiado largo.".to_string());
    }
    if trimmed.contains("..") || trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err("Identificador rechazado por seguridad (caracteres de ruta no permitidos).".to_string());
    }
    Ok(trimmed)
}

#[cfg(target_os = "windows")]
mod win_native {
    use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GetCurrentProcess() -> *mut c_void;
        fn SetProcessWorkingSetSize(
            h_process: *mut c_void,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
        ) -> i32;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x01;

    pub fn protect(plaintext: &str) -> String {
        if plaintext.is_empty() || plaintext.starts_with("dpapi:") {
            return plaintext.to_string();
        }
        let mut bytes = plaintext.as_bytes().to_vec();
        let in_blob = DataBlob {
            cb_data: bytes.len() as u32,
            pb_data: bytes.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };

        if ok != 0 && !out_blob.pb_data.is_null() {
            let slice =
                unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
            let encoded = format!("dpapi:{}", BASE64_STD.encode(slice));
            unsafe {
                LocalFree(out_blob.pb_data as *mut c_void);
            }
            encoded
        } else {
            plaintext.to_string()
        }
    }

    pub fn unprotect(stored: &str) -> String {
        let Some(b64) = stored.strip_prefix("dpapi:") else {
            return stored.to_string();
        };
        let Ok(mut encrypted) = BASE64_STD.decode(b64) else {
            return String::new();
        };
        let in_blob = DataBlob {
            cb_data: encrypted.len() as u32,
            pb_data: encrypted.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                ptr::null(),
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };

        if ok != 0 && !out_blob.pb_data.is_null() {
            let slice =
                unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) };
            let plain = String::from_utf8_lossy(slice).to_string();
            unsafe {
                LocalFree(out_blob.pb_data as *mut c_void);
            }
            plain
        } else {
            String::new()
        }
    }

    /// Asks Windows to trim unused pages from AmoraLauncher's working set while hidden in background.
    pub fn trim_working_set() {
        unsafe {
            let proc = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
        }
    }
}

/// Encrypts a sensitive token using OS user-bound protection (Windows DPAPI).
pub fn protect_secret(value: &Option<String>) -> Option<String> {
    value.as_ref().map(|v| {
        #[cfg(target_os = "windows")]
        {
            win_native::protect(v)
        }
        #[cfg(not(target_os = "windows"))]
        {
            v.clone()
        }
    })
}

/// Decrypts a previously protected token (transparently accepts legacy plaintext values).
pub fn unprotect_secret(value: &Option<String>) -> Option<String> {
    value.as_ref().and_then(|v| {
        #[cfg(target_os = "windows")]
        {
            let plain = win_native::unprotect(v);
            if plain.is_empty() { None } else { Some(plain) }
        }
        #[cfg(not(target_os = "windows"))]
        {
            Some(v.clone())
        }
    })
}

/// Releases idle physical RAM pages back to the OS when the launcher window is hidden.
pub fn trim_process_working_set() {
    #[cfg(target_os = "windows")]
    win_native::trim_working_set();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_path_traversal_ids() {
        assert!(validate_safe_id("opt-1.21.4").is_ok());
        assert!(validate_safe_id("../etc/passwd").is_err());
        assert!(validate_safe_id("a/b").is_err());
        assert!(validate_safe_id("a\\b").is_err());
        assert!(validate_safe_id("").is_err());
    }
}
