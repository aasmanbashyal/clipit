//! Packaging checks for login and native capture integration.

/// The store/sandbox channel that updates this install, if any.
pub fn managed_by(env: impl Fn(&str) -> Option<String>, msix: bool) -> Option<&'static str> {
    if msix {
        Some("Microsoft Store")
    } else if env("FLATPAK_ID").is_some() {
        Some("Flathub")
    } else if env("SNAP").is_some() {
        Some("Snap Store")
    } else if env("APP_SANDBOX_CONTAINER_ID").is_some() {
        Some("Mac App Store")
    } else {
        None
    }
}

pub fn managed_install() -> Option<&'static str> {
    managed_by(|k| std::env::var(k).ok(), is_msix())
}

/// This process runs from an MSIX package (the Store build).
#[cfg(windows)]
pub fn is_msix() -> bool {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut len = 0u32;
    // Packaged: the zero-length probe reports a too-small buffer. Unpackaged:
    // APPMODEL_ERROR_NO_PACKAGE (15700).
    unsafe { GetCurrentPackageFullName(&mut len, None) == ERROR_INSUFFICIENT_BUFFER }
}

#[cfg(not(windows))]
pub fn is_msix() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed() {
        let none = |_: &str| None;
        assert_eq!(managed_by(none, false), None);
        assert_eq!(managed_by(none, true), Some("Microsoft Store"));
        let only = |k: &'static str| move |n: &str| (n == k).then(|| "x".to_string());
        assert_eq!(managed_by(only("FLATPAK_ID"), false), Some("Flathub"));
        assert_eq!(managed_by(only("SNAP"), false), Some("Snap Store"));
        assert_eq!(managed_by(only("APP_SANDBOX_CONTAINER_ID"), false), Some("Mac App Store"));
    }
}
