use std::io::Cursor;

/// A stored picture as PNG bytes and its size in pixels. InPage keeps bitmaps without their file header.
pub fn png(data: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let img = image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(data))
        .and_then(image::DynamicImage::from_decoder)
        .or_else(|_| image::load_from_memory(data))
        .ok()?;
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img.to_rgba8())
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some((out.into_inner(), img.width(), img.height()))
}
