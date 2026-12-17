//! Experimental bridge: capture before creating a GPUI window.
use pinshot_core::raster::Raster;
use std::path::Path;

pub fn capture(exe: &Path) -> Result<Raster, String> {
    // The existing --capture-to command requires a full PinShot build.
    // A private randomly named temp directory is removed on every normal exit path.
    let dir = tempfile::Builder::new().prefix("pinshot-gpui-").tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().join("capture.png");
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--capture-to").arg(&path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let status = cmd.status().map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("Native capture failed ({status}); use full PinShot."));
    }
    let decoded = image::open(&path).map_err(|e| e.to_string())?.to_rgba8();
    let (w,h) = decoded.dimensions();
    let raster = Raster::from_rgba(w,h,decoded.into_raw()).ok_or("Invalid capture")?;
    dir.close().map_err(|e| format!("Could not remove temporary capture: {e}"))?;
    Ok(raster)
}
