// popup for rendering overflow items in their own space

use std::sync::Arc;

use cosmic_theme::Theme;
use tiny_skia::PixmapMut;

use super::Id;
use super::element::{PanelElement, Program};
use super::paint::{self, Area};
use super::press::Interaction;

pub const BORDER_WIDTH: u32 = 1;

pub type OverflowPopupElement = PanelElement<OverflowPopup>;

pub fn overflow_popup_element(
    id: Id,
    logical_width: f32,
    logical_height: f32,
    theme: Arc<Theme>,
    panel_id: usize,
    count: usize,
) -> OverflowPopupElement {
    PanelElement::new(
        OverflowPopup { id, logical_width, logical_height, count },
        ((logical_width).round() as i32, (logical_height).round() as i32),
        theme,
        panel_id,
    )
}

pub struct OverflowPopup {
    pub id: Id,
    pub logical_width: f32,
    pub logical_height: f32,
    pub count: usize,
}

impl Program for OverflowPopup {
    fn paint(
        &self,
        canvas: &mut PixmapMut<'_>,
        theme: &Theme,
        _interaction: Interaction,
        scale: f32,
    ) {
        let area = Area::new(0., 0., canvas.width() as f32, canvas.height() as f32);
        let radius = theme.corner_radii.radius_m.map(|r| r * scale);
        let container = theme.background(theme.frosted_applets);
        let base = container.base;
        paint::fill(canvas, area, radius, [base.red, base.green, base.blue, base.alpha]);
        let divider = container.divider;
        paint::border(
            canvas,
            area,
            radius,
            BORDER_WIDTH as f32 * scale,
            [divider.red, divider.green, divider.blue, divider.alpha],
        );
    }
}
