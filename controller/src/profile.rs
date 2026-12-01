//! Scarlett 1.0.2.1 compatibility profile. Unknown images fail closed.
use std::sync::OnceLock;
static HOST_PATH: OnceLock<String> = OnceLock::new();
pub const IMAGE_NAME: &str = "victory-image-b99f876b74d4a77f.dll";
pub const PE_TIMESTAMP: u32 = 0x6af783d4;
pub const IMAGE_SIZE: u32 = 0x0b06d000;
fn normalize_path(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
    }
}

pub fn set_host(path: String) -> Result<(), String> {
    let path = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    HOST_PATH
        .set(normalize_path(&path.to_string_lossy()))
        .map_err(|_| "Game path already configured".into())
}

pub fn matches_host(path: &str) -> bool {
    HOST_PATH
        .get()
        .is_none_or(|expected| normalize_path(path).eq_ignore_ascii_case(expected))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_windows_paths_match_process_paths() {
        assert_eq!(
            normalize_path(r"\\?\C:\Games\victory.exe"),
            r"C:\Games\victory.exe"
        );
        assert_eq!(
            normalize_path(r"\\?\UNC\server\games\victory.exe"),
            r"\\server\games\victory.exe"
        );
        assert_eq!(
            normalize_path(r"C:\Games\victory.exe"),
            r"C:\Games\victory.exe"
        );
    }
}
