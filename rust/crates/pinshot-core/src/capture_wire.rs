//! Internal capture transport over an inherited anonymous pipe. No image files.
use crate::Raster;
use std::io::{self, Read, Write};

const MAGIC: &[u8; 8] = b"PSRGBA01";
const MAX_BYTES: usize = 256 * 1024 * 1024;

fn size(w: u32, h: u32) -> io::Result<usize> {
    let n = (w as usize).checked_mul(h as usize).and_then(|v| v.checked_mul(4))
        .filter(|&v| v > 0 && v <= MAX_BYTES)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid capture dimensions"))?;
    Ok(n)
}

pub fn write_frame(mut out: impl Write, frame: &Raster) -> io::Result<()> {
    if size(frame.width, frame.height)? != frame.pixels.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid capture buffer"));
    }
    out.write_all(MAGIC)?;
    out.write_all(&frame.width.to_le_bytes())?;
    out.write_all(&frame.height.to_le_bytes())?;
    out.write_all(&frame.pixels)?;
    out.flush()
}

pub fn read_frame(mut input: impl Read) -> io::Result<Raster> {
    let mut header = [0u8; 16];
    input.read_exact(&mut header)?;
    if &header[..8] != MAGIC {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "unknown capture protocol"));
    }
    let w = u32::from_le_bytes(header[8..12].try_into().unwrap());
    let h = u32::from_le_bytes(header[12..16].try_into().unwrap());
    let n = size(w, h)?;
    let mut bytes = vec![0; n];
    input.read_exact(&mut bytes)?;
    Raster::from_rgba(w,h,bytes).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "invalid pixels"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let frame = Raster::from_rgba(2,1,vec![1,2,3,255,4,5,6,255]).unwrap();
        let mut bytes = Vec::new();
        write_frame(&mut bytes,&frame).unwrap();
        assert_eq!(read_frame(bytes.as_slice()).unwrap(),frame);
        assert!(read_frame(&bytes[..bytes.len()-1]).is_err());
    }
    #[test]
    fn invalid_header_and_dimensions() {
        assert!(read_frame(&[0u8;16][..]).is_err());
        for (w,h) in [(0u32,1u32),(u32::MAX,u32::MAX),(16384,16384)] {
            let mut bytes = MAGIC.to_vec();
            bytes.extend(w.to_le_bytes());
            bytes.extend(h.to_le_bytes());
            assert!(read_frame(bytes.as_slice()).is_err());
        }
    }
}
