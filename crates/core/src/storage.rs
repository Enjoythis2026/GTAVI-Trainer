use crate::{Result, model::SavedPlace};
use std::{io::Write, path::PathBuf};
pub fn directory() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("GTAVI Trainer")
        .join("data")
}

pub fn log(message: &str) {
    let dir = directory().join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("trainer-{}.log", std::process::id())))
    {
        let _ = writeln!(file, "{:?} {message}", std::time::SystemTime::now());
    }
}

pub fn load_places() -> Result<Vec<SavedPlace>> {
    let path = directory().join("places.json");
    if !path.exists() {
        return Ok(vec![]);
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 1024 * 1024 {
        return Err("Saved places file too large".into());
    }
    let places: Vec<SavedPlace> = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if places
        .iter()
        .any(|p| !p.position.finite() || !p.heading.is_finite() || p.name.len() > 256)
    {
        return Err("Invalid saved place".into());
    }
    Ok(places)
}

pub fn save_places(places: &[SavedPlace]) -> Result<()> {
    write_json("places.json", places)
}

/// Write a data file atomically, leaving the previous file intact on failure.
pub fn write_json<T: serde::Serialize + ?Sized>(filename: &str, value: &T) -> Result<()> {
    if std::path::Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        != Some(filename)
    {
        return Err("Expected a data filename, not a path".into());
    }
    let directory = directory();
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let temporary = directory.join(format!("{filename}-{}.tmp", std::process::id()));
    let destination = directory.join(filename);
    let mut file = std::fs::File::create(&temporary).map_err(|error| error.to_string())?;
    file.write_all(&bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    let source = crate::win::wide(&temporary.to_string_lossy());
    let target = crate::win::wide(&destination.to_string_lossy());
    unsafe {
        use crate::Win32::Storage::FileSystem::*;
        if MoveFileExW(
            source.as_ptr(),
            target.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        ) == 0
        {
            return Err(crate::win::error("Replace data file"));
        }
    }
    Ok(())
}
