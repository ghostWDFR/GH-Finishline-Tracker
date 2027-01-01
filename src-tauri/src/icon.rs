//! The program's icon as pixels: for the window, the tray and the notices.

const PNG: &[u8] = include_bytes!("../icons/128x128@2x.png");

/// The icon as a file next to the settings, for the services of the desktop that read one.
#[cfg(target_os = "linux")]
pub fn file() -> Option<std::path::PathBuf> {
    let file = crate::settings::data_dir().join("icon.png");
    if std::fs::metadata(&file).map_or(true, |m| m.len() != PNG.len() as u64) {
        crate::fsutil::atomic_write(&file, PNG).ok()?;
    }
    Some(file)
}

/// The icon as RGBA, scaled down to `size` points a side.
pub fn rgba(size: u32) -> egui::IconData {
    let Some((w, h, px)) = decode() else {
        return egui::IconData { rgba: vec![0; (size * size * 4) as usize], width: size, height: size };
    };
    let size = size.min(w).min(h).max(1);
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            // The mean of the covered pixels, weighted by how opaque they are.
            let (x0, x1) = (x * w / size, ((x + 1) * w / size).max(x * w / size + 1));
            let (y0, y1) = (y * h / size, ((y + 1) * h / size).max(y * h / size + 1));
            let (mut sum, mut alpha, mut n) = ([0u32; 3], 0u32, 0u32);
            for yy in y0..y1 {
                for xx in x0..x1 {
                    let i = ((yy * w + xx) * 4) as usize;
                    let a = px[i + 3] as u32;
                    for c in 0..3 {
                        sum[c] += px[i + c] as u32 * a;
                    }
                    alpha += a;
                    n += 1;
                }
            }
            for c in sum {
                out.push(c.checked_div(alpha).unwrap_or(0) as u8);
            }
            out.push((alpha / n.max(1)) as u8);
        }
    }
    egui::IconData { rgba: out, width: size, height: size }
}

fn decode() -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(PNG)).read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    (info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight).then_some((info.width, info.height, buf))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_is_read_and_scaled() {
        let i = super::rgba(32);
        assert_eq!((i.width, i.height, i.rgba.len()), (32, 32, 32 * 32 * 4));
        assert!(i.rgba.chunks(4).any(|p| p[3] > 200));
    }
}
