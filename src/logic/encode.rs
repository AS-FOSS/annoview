//! PNG output. It favours speed over file size: a large image would otherwise take many seconds
//! to save or copy.

use std::io::Write;

/// One pixel of premultiplied BGRA as straight RGBA.
fn straight(p: &[u8]) -> [u8; 4] {
    let (b, g, r, a) = (p[0], p[1], p[2], p[3]);
    let full = |c: u8| match a {
        0 => 0,
        255 => c,
        _ => ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8,
    };
    [full(r), full(g), full(b), a]
}

/// Writes `w` x `h` pixels of premultiplied BGRA rows, `stride` bytes apart, as a PNG. An image
/// with no transparency is written without an alpha channel.
pub fn png(out: impl Write, buf: &[u8], stride: usize, w: i32, h: i32) -> Result<(), png::EncodingError> {
    let (w, h) = (w as usize, h as usize);
    let row = |y: usize| &buf[y * stride..y * stride + w * 4];
    let opaque = (0..h).all(|y| row(y).as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    let channels = if opaque { 3 } else { 4 };
    let mut encoder = png::Encoder::new(out, w as u32, h as u32);
    encoder.set_color(if opaque { png::ColorType::Rgb } else { png::ColorType::Rgba });
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    let mut line = vec![0; w * channels];
    for y in 0..h {
        for (p, q) in row(y).as_chunks::<4>().0.iter().zip(line.chunks_exact_mut(channels)) {
            q.copy_from_slice(&straight(p)[..channels]);
        }
        stream.write_all(&line)?;
    }
    stream.finish()?;
    writer.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(data: &[u8]) -> (png::ColorType, Vec<u8>) {
        let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().expect("header");
        let mut out = vec![0; reader.output_buffer_size().expect("size")];
        let info = reader.next_frame(&mut out).expect("frame");
        out.truncate(info.buffer_size());
        (info.color_type, out)
    }

    #[test]
    fn an_opaque_image_is_written_without_alpha_and_without_the_row_padding() {
        // 2x2 in rows of 12 bytes: blue, green, red, white.
        let buf = [255, 0, 0, 255, 0, 255, 0, 255, 9, 9, 9, 9, 0, 0, 255, 255, 255, 255, 255, 255, 9, 9, 9, 9];
        let mut data = Vec::new();
        png(&mut data, &buf, 12, 2, 2).expect("write");
        assert_eq!(decode(&data), (png::ColorType::Rgb, vec![0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255]));
    }

    #[test]
    fn transparency_is_kept_and_unpremultiplied() {
        // Half transparent red, and fully transparent.
        let buf = [0, 0, 128, 128, 0, 0, 0, 0];
        let mut data = Vec::new();
        png(&mut data, &buf, 8, 2, 1).expect("write");
        assert_eq!(decode(&data), (png::ColorType::Rgba, vec![255, 0, 0, 128, 0, 0, 0, 0]));
    }
}
