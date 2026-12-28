//! Shapes the panel draws itself.
//!
//! Everything is drawn into `Argb8888` memory buffers, which are blue, green,
//! red, alpha in memory, while tiny-skia writes red, green, blue, alpha. Colors
//! go through [`color`] so that the channels end up in the right place.

use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform};

/// Control point distance for approximating a quarter circle with a cubic.
const KAPPA: f32 = 0.552_284_8;

/// An area in buffer pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    fn inset(self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, self.width - 2. * by, self.height - 2. * by)
    }
}

fn color(rgba: [f32; 4]) -> Color {
    let [r, g, b, a] = rgba.map(|c| c.clamp(0., 1.));
    Color::from_rgba(b, g, r, a).unwrap_or(Color::TRANSPARENT)
}

fn paint(rgba: [f32; 4]) -> Paint<'static> {
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(color(rgba));
    paint
}

/// A rectangle with corner radii `[top left, top right, bottom right, bottom
/// left]`.
fn rounded(area: Area, radius: [f32; 4]) -> Option<Path> {
    let Area { x, y, width, height } = area;
    if !(width > 0. && height > 0.) {
        return None;
    }
    let max = width.min(height) / 2.;
    let [tl, tr, br, bl] = radius.map(|r| r.clamp(0., max));
    let (right, bottom) = (x + width, y + height);

    let mut path = PathBuilder::new();
    path.move_to(x + tl, y);
    path.line_to(right - tr, y);
    path.cubic_to(right - tr + tr * KAPPA, y, right, y + tr - tr * KAPPA, right, y + tr);
    path.line_to(right, bottom - br);
    path.cubic_to(
        right,
        bottom - br + br * KAPPA,
        right - br + br * KAPPA,
        bottom,
        right - br,
        bottom,
    );
    path.line_to(x + bl, bottom);
    path.cubic_to(x + bl - bl * KAPPA, bottom, x, bottom - bl + bl * KAPPA, x, bottom - bl);
    path.line_to(x, y + tl);
    path.cubic_to(x, y + tl - tl * KAPPA, x + tl - tl * KAPPA, y, x + tl, y);
    path.close();
    path.finish()
}

pub fn fill(canvas: &mut PixmapMut<'_>, area: Area, radius: [f32; 4], rgba: [f32; 4]) {
    if let Some(path) = rounded(area, radius) {
        canvas.fill_path(&path, &paint(rgba), FillRule::Winding, Transform::identity(), None);
    }
}

/// A border lying entirely inside `area`.
pub fn border(
    canvas: &mut PixmapMut<'_>,
    area: Area,
    radius: [f32; 4],
    width: f32,
    rgba: [f32; 4],
) {
    if width <= 0. {
        return;
    }
    let inner_radius = radius.map(|r| (r - width / 2.).max(0.));
    if let Some(path) = rounded(area.inset(width / 2.), inner_radius) {
        let stroke = Stroke { width, ..Stroke::default() };
        canvas.stroke_path(&path, &paint(rgba), &stroke, Transform::identity(), None);
    }
}

/// Three dots in a row or a column, filling a square of side `size` at `x`,
/// `y`.
pub fn dots(
    canvas: &mut PixmapMut<'_>,
    (x, y): (f32, f32),
    size: f32,
    horizontal: bool,
    rgba: [f32; 4],
) {
    let radius = size / 10.;
    for along in [0.2, 0.5, 0.8] {
        let (cx, cy) = if horizontal { (along, 0.5) } else { (0.5, along) };
        if let Some(path) = PathBuilder::from_circle(x + cx * size, y + cy * size, radius) {
            canvas.fill_path(&path, &paint(rgba), FillRule::Winding, Transform::identity(), None);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    /// The color at a pixel, as `[red, green, blue, alpha]` as a compositor
    /// reading `Argb8888` sees it.
    pub fn pixel(map: &Pixmap, x: u32, y: u32) -> [u8; 4] {
        let p = map.pixel(x, y).unwrap();
        [p.blue(), p.green(), p.red(), p.alpha()]
    }

    #[test]
    fn colors_keep_their_channels_in_argb8888() {
        let mut map = Pixmap::new(4, 4).unwrap();
        fill(&mut map.as_mut(), Area::new(0., 0., 4., 4.), [0.; 4], [1., 0., 0., 1.]);
        // Bytes in memory are blue, green, red, alpha.
        assert_eq!(&map.data()[0..4], &[0, 0, 255, 255]);
        assert_eq!(pixel(&map, 1, 1), [255, 0, 0, 255]);
    }

    #[test]
    fn corners_are_rounded_one_by_one() {
        let mut map = Pixmap::new(20, 20).unwrap();
        fill(&mut map.as_mut(), Area::new(0., 0., 20., 20.), [8., 0., 8., 0.], [1.; 4]);
        assert_eq!(pixel(&map, 0, 0)[3], 0, "top left is cut");
        assert_eq!(pixel(&map, 19, 19)[3], 0, "bottom right is cut");
        assert_eq!(pixel(&map, 19, 0)[3], 255, "top right is square");
        assert_eq!(pixel(&map, 0, 19)[3], 255, "bottom left is square");
    }

    #[test]
    fn a_border_stays_inside_its_area() {
        let mut map = Pixmap::new(12, 12).unwrap();
        border(&mut map.as_mut(), Area::new(2., 2., 8., 8.), [0.; 4], 1., [1.; 4]);
        assert_eq!(pixel(&map, 2, 5)[3], 255);
        assert_eq!(pixel(&map, 1, 5)[3], 0);
        assert_eq!(pixel(&map, 5, 5)[3], 0);
    }

    #[test]
    fn empty_areas_draw_nothing() {
        let mut map = Pixmap::new(4, 4).unwrap();
        fill(&mut map.as_mut(), Area::new(0., 0., 0., 4.), [2.; 4], [1.; 4]);
        border(&mut map.as_mut(), Area::new(0., 0., 1., 1.), [0.; 4], 4., [1.; 4]);
        assert!(map.data().iter().all(|&b| b == 0));
    }
}
