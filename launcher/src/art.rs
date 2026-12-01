//! Header artwork. The picture comes from the user's own game folder at run time (the
//! package's splash screen, else its largest logo); the launcher ships no artwork of any title.
//! Without a folder or a picture, a plain dark gradient is used.
use eframe::egui::ColorImage;
use std::path::{Path, PathBuf};

/// The picture to use from a game folder: `xbs_splash.png`, else the largest `xbs_logo_*.png`.
pub fn pick(game: &Path) -> Option<PathBuf> {
    let splash = game.join("xbs_splash.png");
    if splash.is_file() {
        return Some(splash);
    }
    std::fs::read_dir(game)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.starts_with("xbs_logo_") && n.ends_with(".png")
        })
        .filter_map(|e| Some((e.metadata().ok()?.len(), e.path())))
        .max_by_key(|(len, _)| *len)
        .map(|(_, p)| p)
}

/// The longest side a picture may have before it is scaled down.
const FIT: u32 = 1600;
/// A picture with a side longer than this is not decoded at all (the plain gradient is used): no
/// real splash is that large, and a texture with a side over the card's limit stops the program.
const MAX_SIDE: u32 = 8192;

/// Loads the folder's picture, scaled down to fit 1600 x 1600. None when there is none, or when
/// its size is absurd.
pub fn from_game(game: &Path) -> Option<ColorImage> {
    let path = pick(game)?;
    // The size is read from the header first, so an absurd file is never decoded.
    let (w, h) = image::ImageReader::open(&path).ok()?.with_guessed_format().ok()?.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let img = image::open(&path).ok()?;
    let img = if img.width() > FIT || img.height() > FIT { img.thumbnail(FIT, FIT) } else { img };
    let rgba = img.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// A plain dark vertical gradient.
pub fn fallback() -> ColorImage {
    let (w, h) = (64usize, 256usize);
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let t = y as f32 / (h - 1) as f32;
        let c = |a: f32, b: f32| (a + (b - a) * t) as u8;
        for _ in 0..w {
            pixels.extend_from_slice(&[c(34., 12.), c(28., 10.), c(48., 18.), 255]);
        }
    }
    ColorImage::from_rgba_unmultiplied([w, h], &pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_splash_then_largest_logo() {
        let d = std::env::temp_dir().join(format!("sp-art-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert_eq!(pick(&d), None);
        std::fs::write(d.join("xbs_logo_44.png"), [0u8; 10]).unwrap();
        std::fs::write(d.join("xbs_logo_150.png"), [0u8; 50]).unwrap();
        assert_eq!(pick(&d), Some(d.join("xbs_logo_150.png")));
        std::fs::write(d.join("xbs_splash.png"), [0u8; 5]).unwrap();
        assert_eq!(pick(&d), Some(d.join("xbs_splash.png")));
        assert!(from_game(&d).is_none()); // not a real PNG
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_very_tall_picture_is_left_out_and_a_tall_one_is_scaled_down() {
        let d = std::env::temp_dir().join(format!("sp-art-tall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let splash = d.join("xbs_splash.png");
        // Taller than any card's largest texture side: not loaded.
        image::RgbaImage::new(4, 20_000).save(&splash).unwrap();
        assert!(from_game(&d).is_none());
        // Narrow but tall: both sides are held to the limit.
        image::RgbaImage::new(4, 3000).save(&splash).unwrap();
        let img = from_game(&d).expect("a picture");
        assert!(img.size[1] <= 1600 && img.size[0] >= 1 && img.size[0] <= 4, "{:?}", img.size);
        // A normal picture is kept as it is.
        image::RgbaImage::new(640, 360).save(&splash).unwrap();
        assert_eq!(from_game(&d).map(|i| i.size), Some([640, 360]));
        let _ = std::fs::remove_dir_all(&d);
    }
}
