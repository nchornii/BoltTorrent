//! The pictures of the news: fetched once by the services (`Backend::update_picture` checks them
//! against the signed file), then read, cut and made smaller off the window's thread to exactly
//! the pixels their box has on this screen. They are let go when the window closes.

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use gpui_kit::{
    AnyElement, Bounds, Context, Corners, Hsla, IntoElement as _, Pixels, RenderImage, Styled as _,
    canvas, point, px, size,
};
use image::{AnimationDecoder as _, ImageDecoder as _, ImageReader, RgbaImage, imageops};

use crate::views::after::After as _;
use crate::api::Picture;

/// More than any picture of ours has at a side.
const SIDE_MAX: u32 = 4096;

/// A picture, or why there is none.
#[derive(Clone)]
pub enum Look {
    /// It is on its way.
    Waits,
    Here(Arc<Still>),
    /// It could not be had: no connection, or a file nobody can read.
    Missing,
}

pub struct Still {
    pub image: Arc<RenderImage>,
    /// More than one frame: it can be played.
    pub film: bool,
}

enum File {
    Asked,
    There(PathBuf),
    Missing,
}

/// A picture in a box of so many device pixels.
type Cut = (String, u32, u32);

/// What the open window has of its pictures.
#[derive(Default)]
pub struct Shelf {
    files: HashMap<String, File>,
    cut: HashMap<Cut, Look>,
}

/// Who holds a shelf: a view of the window.
pub trait Shelved: Sized + 'static {
    fn shelf(&mut self) -> &mut Shelf;
    fn fetch(&self, picture: &Picture, cx: &mut Context<Self>) -> crate::api::Call<PathBuf>;
}

impl Shelf {
    /// The file of a picture that is here already.
    pub fn file(&self, picture: &Picture) -> Option<PathBuf> {
        match self.files.get(&key(picture)) {
            Some(File::There(path)) => Some(path.clone()),
            _ => None,
        }
    }

    pub fn missing(&self, picture: &Picture) -> bool {
        matches!(self.files.get(&key(picture)), Some(File::Missing))
    }

    /// Everything read goes, from the sprite atlas too; what could not be had is asked for again
    /// next time.
    pub fn clear(&mut self, cx: &mut gpui_kit::App) {
        for (_, look) in self.cut.drain() {
            if let Look::Here(still) = look {
                cx.drop_image(still.image.clone(), None);
            }
        }
        self.files.retain(|_, f| matches!(f, File::There(_)));
    }
}

fn key(picture: &Picture) -> String {
    picture.sha256.clone()
}

/// The picture for a box `w` by `h` device pixels; asks for it the first time.
pub fn look<V: Shelved>(
    view: &mut V,
    picture: &Picture,
    (w, h): (u32, u32),
    cx: &mut Context<V>,
) -> Look {
    if w == 0 || h == 0 {
        return Look::Waits;
    }
    let (key, shelf) = (key(picture), view.shelf());
    let path = match shelf.files.get(&key) {
        Some(File::Missing) => return Look::Missing,
        Some(File::Asked) => return Look::Waits,
        Some(File::There(path)) => path.clone(),
        None => {
            shelf.files.insert(key.clone(), File::Asked);
            let call = view.fetch(picture, cx);
            cx.after(call, move |v, got, cx| {
                let file = match got {
                    Ok(path) => File::There(path),
                    Err(e) => {
                        tracing::info!("A picture of the news did not come: {e:#}");
                        File::Missing
                    }
                };
                v.shelf().files.insert(key, file);
                cx.notify();
            });
            return Look::Waits;
        }
    };
    let cut: Cut = (key, w, h);
    if let Some(look) = shelf.cut.get(&cut) {
        return look.clone();
    }
    // While the window's edge is dragged each pixel would ask for a cut of its own: one of nearly
    // this size does.
    let near = |c: &Cut| c.0 == cut.0 && c.1.abs_diff(w) * 8 < w;
    let near = shelf.cut.iter().find(|(c, look)| near(c) && matches!(look, Look::Here(_)));
    if let Some((_, look)) = near {
        return look.clone();
    }
    shelf.cut.insert(cut.clone(), Look::Waits);
    let job = cx.background_executor().spawn(async move { read(&path, w, h) });
    cx.after(job, move |v, still, cx| {
        let look = match still {
            Ok(still) => Look::Here(Arc::new(still)),
            Err(e) => {
                tracing::warn!("A picture of the news cannot be read: {e:#}");
                Look::Missing
            }
        };
        // The window closed meanwhile: nothing waits for it.
        if let Some(waits) = v.shelf().cut.get_mut(&cut) {
            *waits = look;
            cx.notify();
        }
    });
    Look::Waits
}

/// The picture (a film's first frame) that fills `w` by `h`: made smaller to the box, what sticks
/// out cut off evenly. GPUI's own shrinking takes one pixel of four and leaves letters ragged.
fn read(path: &std::path::Path, w: u32, h: u32) -> anyhow::Result<Still> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(SIDE_MAX);
    limits.max_image_height = Some(SIDE_MAX);
    reader.limits(limits);
    let (whole, film) = if reader.format() == Some(image::ImageFormat::WebP) {
        let mut frames = frames(path)?;
        let first = frames.next().ok_or_else(|| anyhow::anyhow!("no frame in it"))??;
        let film = frames.next().is_some();
        (first.into_buffer(), film)
    } else {
        (reader.decode()?.into_rgba8(), false)
    };
    let (iw, ih) = whole.dimensions();
    let scale = (f64::from(w) / f64::from(iw)).max(f64::from(h) / f64::from(ih));
    let cw = ((f64::from(w) / scale).round() as u32).clamp(1, iw);
    let ch = ((f64::from(h) / scale).round() as u32).clamp(1, ih);
    let part = imageops::crop_imm(&whole, (iw - cw) / 2, (ih - ch) / 2, cw, ch).to_image();
    let cut = if (cw, ch) == (w, h) {
        part
    } else {
        imageops::resize(&part, w, h, imageops::FilterType::CatmullRom)
    };
    Ok(Still { image: Arc::new(render(cut)), film })
}

/// The frames of a WebP, read one after another as they are taken.
pub fn frames(path: &std::path::Path) -> anyhow::Result<image::Frames<'static>> {
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let decoder = image::codecs::webp::WebPDecoder::new(file)?;
    let (w, h) = decoder.dimensions();
    anyhow::ensure!(w <= SIDE_MAX && h <= SIDE_MAX, "the picture is too large");
    Ok(decoder.into_frames())
}

/// GPUI wants blue first.
pub fn render(mut buffer: RgbaImage) -> RenderImage {
    for p in buffer.pixels_mut() {
        p.0.swap(0, 2);
    }
    RenderImage::new(vec![image::Frame::new(buffer)])
}

/// How many device pixels a box of `w` by `h` has.
pub fn device(w: f32, h: f32, window: &gpui_kit::Window) -> (u32, u32) {
    let k = window.scale_factor();
    ((w * k).round() as u32, (h * k).round() as u32)
}

/// A picture that fills its box, its corners rounded, over the box's hairline: a light picture on
/// a light ground has no edge of its own.
pub fn paint(
    image: Arc<RenderImage>,
    corners: Corners<Pixels>,
    edge: Hsla,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |b, (), window, _| {
            let b = whole(b, window.scale_factor());
            let _ = window.paint_image(b, b, corners, image, 0, false);
            let line = gpui_kit::outline(b, edge, gpui_kit::BorderStyle::Solid);
            window.paint_quad(line.corner_radii(corners));
        },
    )
    .size_full()
    .into_any_element()
}

/// Moved by less than a pixel, so that each pixel of the picture falls on one of the screen.
fn whole(b: Bounds<Pixels>, scale: f32) -> Bounds<Pixels> {
    let at = |v: Pixels| px((v.as_f32() * scale).round() / scale);
    Bounds::new(
        point(at(b.origin.x), at(b.origin.y)),
        size(at(b.size.width), at(b.size.height)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn media(file: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/media/releases/2.6.0").join(file)
    }

    #[test]
    fn a_picture_is_cut_to_its_box() {
        let still = read(&media("stops.png"), 300, 200).unwrap();
        assert!(!still.film);
        let s = still.image.size(0);
        assert_eq!((s.width.0, s.height.0), (300, 200));
        // A box of another shape: the sides are cut, nothing is squeezed.
        let still = read(&media("cover.png"), 200, 200).unwrap();
        assert_eq!(still.image.size(0).width.0, 200);
    }

    #[test]
    fn a_film_is_known_and_its_frames_come_one_by_one() {
        let still = read(&media("rename.webp"), 300, 200).unwrap();
        assert!(still.film);
        assert!(!read(&media("cover.png"), 30, 10).unwrap().film);
        let mut all = frames(&media("rename.webp")).unwrap();
        assert!(all.next().unwrap().is_ok() && all.next().unwrap().is_ok());
    }

    #[test]
    fn what_is_no_picture_is_an_error() {
        assert!(read(&media("nothing.png"), 10, 10).is_err());
        assert!(read(std::path::Path::new(file!()), 10, 10).is_err());
    }
}
