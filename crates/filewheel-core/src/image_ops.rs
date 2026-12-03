//! Image engine (prototype): pure-Rust `image` crate, no native dependencies.
//! libvips remains the candidate for the production engine (see DISCOVERY_REPORT §5).

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Rgb, RgbImage};

use crate::detect::{detect, FileKind};
use crate::error::{Error, Result};
use crate::output::{write_new, OutputName};

const JPEG_QUALITY: u8 = 90;
const JPEG_COMPRESS_QUALITY: u8 = 72;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageTarget {
    Jpeg,
    Png,
    Webp,
    Tiff,
    Bmp,
    Gif,
}

impl ImageTarget {
    pub fn extension(self) -> &'static str {
        match self {
            ImageTarget::Jpeg => "jpg",
            ImageTarget::Png => "png",
            ImageTarget::Webp => "webp",
            ImageTarget::Tiff => "tiff",
            ImageTarget::Bmp => "bmp",
            ImageTarget::Gif => "gif",
        }
    }

    fn from_kind(kind: FileKind) -> Option<Self> {
        Some(match kind {
            FileKind::Jpeg => ImageTarget::Jpeg,
            FileKind::Png => ImageTarget::Png,
            FileKind::Webp => ImageTarget::Webp,
            FileKind::Tiff => ImageTarget::Tiff,
            FileKind::Bmp => ImageTarget::Bmp,
            FileKind::Gif => ImageTarget::Gif,
            _ => return None,
        })
    }
}

/// Load an image, applying its EXIF orientation so phone photos stay upright.
pub fn load(path: &Path) -> Result<(DynamicImage, Vec<String>)> {
    let mut notes = Vec::new();
    let reader = ImageReader::open(path)
        .map_err(|e| Error::Read(crate::error::friendly_io(&e)))?
        .with_guessed_format()
        .map_err(|e| Error::Read(crate::error::friendly_io(&e)))?;
    let mut decoder = reader.into_decoder().map_err(corrupt)?;
    let orientation = decoder.orientation().map_err(corrupt)?;
    let mut img = DynamicImage::from_decoder(decoder).map_err(corrupt)?;
    img.apply_orientation(orientation);

    if detect(path) == FileKind::Gif && is_animated_gif(path) {
        notes.push("animated GIF — only the first frame was used".into());
    }
    Ok((img, notes))
}

fn corrupt(e: image::ImageError) -> Error {
    match e {
        image::ImageError::Limits(_) => {
            Error::Unsupported("The image is too large to process.".into())
        }
        image::ImageError::Unsupported(u) => {
            Error::Unsupported(format!("This image variant is not supported ({u})."))
        }
        other => Error::Corrupt {
            kind: "image",
            detail: other.to_string(),
        },
    }
}

fn is_animated_gif(path: &Path) -> bool {
    use image::AnimationDecoder;
    let Ok(file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(dec) = image::codecs::gif::GifDecoder::new(std::io::BufReader::new(file)) else {
        return false;
    };
    dec.into_frames().take(2).count() > 1
}

/// Encode `img` in `target` format into `w`.
pub fn encode(
    img: &DynamicImage,
    target: ImageTarget,
    jpeg_quality: u8,
    w: &mut dyn Write,
) -> Result<()> {
    let enc_err = |e: image::ImageError| Error::Write(e.to_string());
    match target {
        ImageTarget::Jpeg => {
            let rgb = flatten_on_white(img);
            JpegEncoder::new_with_quality(w, jpeg_quality)
                .write_image(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    image::ExtendedColorType::Rgb8,
                )
                .map_err(enc_err)
        }
        ImageTarget::Png => {
            let img = to_8bit(img);
            PngEncoder::new_with_quality(w, CompressionType::Best, PngFilter::Adaptive)
                .write_image(
                    img.as_bytes(),
                    img.width(),
                    img.height(),
                    img.color().into(),
                )
                .map_err(enc_err)
        }
        ImageTarget::Webp => {
            // The pure-Rust encoder is lossless only.
            let rgba = img.to_rgba8();
            WebPEncoder::new_lossless(w)
                .write_image(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(enc_err)
        }
        ImageTarget::Tiff | ImageTarget::Bmp | ImageTarget::Gif => {
            // These encoders need a seekable writer: encode into memory, then copy.
            let fmt = match target {
                ImageTarget::Tiff => ImageFormat::Tiff,
                ImageTarget::Bmp => ImageFormat::Bmp,
                _ => ImageFormat::Gif,
            };
            let img = match target {
                ImageTarget::Gif => DynamicImage::ImageRgba8(img.to_rgba8()),
                _ => to_8bit(img),
            };
            let mut buf = Cursor::new(Vec::new());
            img.write_to(&mut buf, fmt).map_err(enc_err)?;
            w.write_all(buf.get_ref())?;
            Ok(())
        }
    }
}

/// JPG has no transparency: composite transparent pixels onto white instead of black.
fn flatten_on_white(img: &DynamicImage) -> RgbImage {
    if !img.color().has_alpha() {
        return img.to_rgb8();
    }
    let rgba = img.to_rgba8();
    let mut out = RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as u32;
        let blend = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        out.put_pixel(x, y, Rgb([blend(p[0]), blend(p[1]), blend(p[2])]));
    }
    out
}

fn to_8bit(img: &DynamicImage) -> DynamicImage {
    if img.color().has_alpha() {
        DynamicImage::ImageRgba8(img.to_rgba8())
    } else if matches!(img, DynamicImage::ImageLuma8(_)) {
        img.clone()
    } else {
        DynamicImage::ImageRgb8(img.to_rgb8())
    }
}

/// Convert an image to another format, saved beside the original.
pub fn convert(src: &Path, target: ImageTarget) -> Result<(PathBuf, Vec<String>)> {
    let (img, mut notes) = load(src)?;
    if target == ImageTarget::Jpeg && img.color().has_alpha() {
        notes.push("transparent areas were filled with white (JPG has no transparency)".into());
    }
    if target == ImageTarget::Gif {
        notes.push("GIF supports 256 colours — photos may show banding".into());
    }
    let out = write_new(&OutputName::beside(src, "", target.extension()), |w| {
        encode(&img, target, JPEG_QUALITY, w)
    })?;
    Ok((out, notes))
}

/// Resize to 50% width and height, keeping the original format.
pub fn resize_half(src: &Path) -> Result<(PathBuf, Vec<String>)> {
    let kind = detect(src);
    let target = ImageTarget::from_kind(kind).ok_or_else(|| {
        Error::Unsupported(format!("{} images can't be resized yet.", kind.label()))
    })?;
    let (img, notes) = load(src)?;
    let (w, h) = ((img.width() / 2).max(1), (img.height() / 2).max(1));
    let resized = img.resize_exact(w, h, FilterType::Lanczos3);
    let out = write_new(
        &OutputName::beside(src, " (50%)", target.extension()),
        |wr| encode(&resized, target, JPEG_QUALITY, wr),
    )?;
    Ok((out, notes))
}

pub enum CompressResult {
    Written(PathBuf, Vec<String>),
    /// The compressed version would not be smaller, so nothing was saved.
    NotSmaller,
}

/// Compress JPG (re-encode at lower quality) or PNG (maximum lossless compression).
/// Only keeps the result if it is actually smaller than the original.
pub fn compress(src: &Path) -> Result<CompressResult> {
    let kind = detect(src);
    let target = match kind {
        FileKind::Jpeg => ImageTarget::Jpeg,
        FileKind::Png => ImageTarget::Png,
        other => {
            return Err(Error::Unsupported(format!(
                "Compression for {} is not supported yet.",
                other.label()
            )))
        }
    };
    let original_size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(u64::MAX);
    let (img, notes) = load(src)?;

    let mut encoded = Vec::new();
    encode(&img, target, JPEG_COMPRESS_QUALITY, &mut encoded)?;
    if encoded.len() as u64 >= original_size {
        return Ok(CompressResult::NotSmaller);
    }
    let saved = 100 - (encoded.len() as u64 * 100 / original_size.max(1));
    let out = write_new(
        &OutputName::beside(src, " (compressed)", target.extension()),
        |w| Ok(w.write_all(&encoded)?),
    )?;
    let mut notes = notes;
    notes.push(format!("{saved}% smaller"));
    Ok(CompressResult::Written(out, notes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn sample_rgba(dir: &Path, name: &str, fmt: ImageFormat) -> PathBuf {
        let mut img = RgbaImage::new(64, 48);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = Rgba([
                (x * 4) as u8,
                (y * 5) as u8,
                128,
                if x < 8 { 0 } else { 255 },
            ]);
        }
        let path = dir.join(name);
        DynamicImage::ImageRgba8(img)
            .save_with_format(&path, fmt)
            .unwrap();
        path
    }

    #[test]
    fn converts_to_every_target_and_output_is_valid() {
        let dir = tempfile::tempdir().unwrap();
        let src = sample_rgba(dir.path(), "pic.png", ImageFormat::Png);
        let before = std::fs::read(&src).unwrap();
        for target in [
            ImageTarget::Jpeg,
            ImageTarget::Webp,
            ImageTarget::Tiff,
            ImageTarget::Bmp,
            ImageTarget::Gif,
            ImageTarget::Png,
        ] {
            let (out, _) = convert(&src, target).unwrap();
            let decoded =
                image::open(&out).unwrap_or_else(|e| panic!("{target:?} output invalid: {e}"));
            assert_eq!((decoded.width(), decoded.height()), (64, 48), "{target:?}");
            assert_ne!(out, src);
        }
        assert_eq!(
            std::fs::read(&src).unwrap(),
            before,
            "original must be untouched"
        );
    }

    #[test]
    fn jpg_flattens_transparency_on_white() {
        let dir = tempfile::tempdir().unwrap();
        let src = sample_rgba(dir.path(), "t.png", ImageFormat::Png);
        let (out, notes) = convert(&src, ImageTarget::Jpeg).unwrap();
        let px = image::open(out).unwrap().to_rgb8().get_pixel(1, 1).0;
        assert!(
            px.iter().all(|&c| c > 240),
            "transparent pixel should be white, got {px:?}"
        );
        assert!(notes.iter().any(|n| n.contains("white")));
    }

    #[test]
    fn resize_halves_dimensions_and_keeps_format() {
        let dir = tempfile::tempdir().unwrap();
        let src = sample_rgba(dir.path(), "big.png", ImageFormat::Png);
        let (out, _) = resize_half(&src).unwrap();
        assert_eq!(out.file_name().unwrap(), "big (50%).png");
        let img = image::open(out).unwrap();
        assert_eq!((img.width(), img.height()), (32, 24));
    }

    #[test]
    fn compress_jpeg_is_smaller_or_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        let mut img = RgbImage::new(400, 300);
        for (x, y, p) in img.enumerate_pixels_mut() {
            *p = Rgb([((x * y) % 256) as u8, (x % 256) as u8, (y % 256) as u8]);
        }
        let mut f = std::fs::File::create(&path).unwrap();
        JpegEncoder::new_with_quality(&mut f, 100)
            .write_image(img.as_raw(), 400, 300, image::ExtendedColorType::Rgb8)
            .unwrap();
        drop(f);
        match compress(&path).unwrap() {
            CompressResult::Written(out, _) => {
                assert!(
                    std::fs::metadata(&out).unwrap().len()
                        < std::fs::metadata(&path).unwrap().len()
                );
            }
            CompressResult::NotSmaller => panic!("a quality-100 JPEG should compress"),
        }
    }

    #[test]
    fn corrupt_image_reports_error_without_output() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.png");
        let mut bytes = std::fs::read(sample_rgba(dir.path(), "ok.png", ImageFormat::Png)).unwrap();
        bytes.truncate(60);
        std::fs::write(&path, bytes).unwrap();
        assert!(convert(&path, ImageTarget::Jpeg).is_err());
        assert!(!dir.path().join("broken.jpg").exists());
    }
}
