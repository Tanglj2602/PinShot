//! Capture before creating a GPUI window, without writing screenshots to disk.
use pinshot_core::{capture_wire, raster::Raster};
use std::{io::Read, path::Path, process::{Command, Stdio}};

pub fn capture(exe: &Path) -> Result<Raster, String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--capture-rgba").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::inherit());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let result: Result<Raster, String> = (|| {
        let mut stream = child.stdout.take().ok_or("Missing capture pipe")?;
        let frame = capture_wire::read_frame(&mut stream).map_err(|e| e.to_string())?;
        let mut extra = [0u8; 1];
        if stream.read(&mut extra).map_err(|e| e.to_string())? != 0 {
            return Err("Unexpected trailing capture data".into());
        }
        Ok(frame)
    })();
    if result.is_err() { let _ = child.kill(); }
    let status = child.wait().map_err(|e| e.to_string())?;
    let frame = result?;
    if !status.success() { return Err(format!("Native capture failed: {status}")); }
    Ok(frame)
}
