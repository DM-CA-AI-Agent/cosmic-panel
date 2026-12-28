// Element for rendering a panel background

use std::sync::Arc;

use cosmic_panel_config::PanelAnchor;
use cosmic_theme::Theme;
use tiny_skia::PixmapMut;

use super::element::{PanelElement, Program};
use super::paint::{self, Area};
use super::press::Interaction;

pub type BackgroundElement = PanelElement<Background>;

/// Border drawn around the panel
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelBorder {
    None,
    /// 4 sides
    Full,
    /// single line on the side facing away from the anchored edge
    Side(PanelAnchor),
}

#[allow(clippy::too_many_arguments)]
pub fn background_element(
    logical_width: i32,
    logical_height: i32,
    radius: [f32; 4],
    theme: Arc<Theme>,
    panel_id: usize,
    logical_pos: [f32; 2],
    color: [f32; 4],
    scale: f64,
    border: PanelBorder,
    border_width: f32,
) -> BackgroundElement {
    PanelElement::new(
        Background {
            logical_width,
            logical_height,
            radius,
            logical_pos: (logical_pos[0].round() as i32, logical_pos[1].round() as i32),
            color,
            scale,
            border,
            border_width,
        },
        (logical_width, logical_height),
        theme,
        panel_id,
    )
}

pub struct Background {
    pub logical_width: i32,
    pub logical_height: i32,
    /// `[top left, top right, bottom right, bottom left]`
    pub radius: [f32; 4],
    pub logical_pos: (i32, i32),
    pub color: [f32; 4],
    pub scale: f64,
    pub border: PanelBorder,
    pub border_width: f32,
}

impl Program for Background {
    fn paint(
        &self,
        canvas: &mut PixmapMut<'_>,
        theme: &Theme,
        _interaction: Interaction,
        scale: f32,
    ) {
        let area = Area::new(0., 0., canvas.width() as f32, canvas.height() as f32);
        let radius = self.radius.map(|r| r * scale);
        paint::fill(canvas, area, radius, self.color);

        // no border when panel is fully transparent
        if self.color[3] < 0.01 {
            return;
        }
        let divider = theme.bg_divider();
        let divider = [divider.red, divider.green, divider.blue, divider.alpha];
        let line = self.border_width * scale;
        match self.border {
            PanelBorder::None => {},
            PanelBorder::Full => paint::border(canvas, area, radius, line, divider),
            // The line runs along the edge facing the screen's middle, and
            // stops short of the corners.
            PanelBorder::Side(anchor) => {
                let [tl, tr, br, bl] = radius;
                let line_area = match anchor {
                    PanelAnchor::Bottom => Area::new(tl, 0., area.width - tl - tr, line),
                    PanelAnchor::Top => {
                        Area::new(bl, area.height - line, area.width - bl - br, line)
                    },
                    PanelAnchor::Left => {
                        Area::new(area.width - line, tr, line, area.height - tr - br)
                    },
                    PanelAnchor::Right => Area::new(0., tl, line, area.height - tl - bl),
                };
                paint::fill(canvas, line_area, [0.; 4], divider);
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::elements::paint::tests::pixel;
    use tiny_skia::Pixmap;

    fn draw(border: PanelBorder, alpha: f32) -> Pixmap {
        let background = Background {
            logical_width: 20,
            logical_height: 10,
            radius: [0.; 4],
            logical_pos: (0, 0),
            color: [0., 0., 0., alpha],
            scale: 1.,
            border,
            border_width: 1.,
        };
        let mut map = Pixmap::new(20, 10).unwrap();
        background.paint(&mut map.as_mut(), &Theme::dark_default(), Interaction::default(), 1.);
        map
    }

    #[test]
    fn a_side_border_is_on_the_edge_away_from_the_anchor() {
        for (anchor, edge, opposite) in [
            (PanelAnchor::Bottom, (10, 0), (10, 9)),
            (PanelAnchor::Top, (10, 9), (10, 0)),
            (PanelAnchor::Left, (19, 5), (0, 5)),
            (PanelAnchor::Right, (0, 5), (19, 5)),
        ] {
            let map = draw(PanelBorder::Side(anchor), 1.);
            assert_ne!(pixel(&map, edge.0, edge.1), [0, 0, 0, 255], "{anchor:?}");
            assert_eq!(pixel(&map, opposite.0, opposite.1), [0, 0, 0, 255], "{anchor:?}");
        }
    }

    #[test]
    fn a_transparent_panel_has_no_border() {
        let map = draw(PanelBorder::Full, 0.);
        assert!(map.data().iter().all(|&b| b == 0));
    }
}
