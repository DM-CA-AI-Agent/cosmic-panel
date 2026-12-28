// element for rendering a button that toggles the overflow popup when clicked

use std::sync::Arc;

use cosmic_theme::Theme;
use tiny_skia::PixmapMut;

use super::Id;
use super::element::{PanelElement, Program};
use super::paint::{self, Area};
use super::press::Interaction;
use crate::xdg_shell_wrapper::shared_state::GlobalState;

pub type OverflowButtonElement = PanelElement<OverflowButton>;

/// Space around the icon, in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonPadding {
    pub vertical: f32,
    pub horizontal: f32,
}

pub fn overflow_button_element(
    id: Id,
    icon_size: u16,
    padding: ButtonPadding,
    horizontal_dots: bool,
    theme: Arc<Theme>,
    panel_id: usize,
) -> OverflowButtonElement {
    let size = (
        (f32::from(icon_size) + 2. * padding.horizontal).round() as i32,
        (f32::from(icon_size) + 2. * padding.vertical).round() as i32,
    );
    PanelElement::new(
        OverflowButton { id, icon_size, horizontal_dots, panel_id },
        size,
        theme,
        panel_id,
    )
}

pub fn with_id<T>(b: &OverflowButtonElement, f: impl Fn(&Id) -> T) -> T {
    b.with_program(|p| f(&p.id))
}

pub struct OverflowButton {
    pub id: Id,
    icon_size: u16,
    horizontal_dots: bool,
    panel_id: usize,
}

impl Program for OverflowButton {
    fn paint(
        &self,
        canvas: &mut PixmapMut<'_>,
        theme: &Theme,
        interaction: Interaction,
        scale: f32,
    ) {
        let area = Area::new(0., 0., canvas.width() as f32, canvas.height() as f32);
        let component = &theme.text_button;
        let background = if interaction.pressed {
            component.pressed
        } else if interaction.hovered {
            component.hover
        } else {
            component.base
        };
        paint::fill(
            canvas,
            area,
            theme.corner_radii.radius_xl.map(|r| r * scale),
            [background.red, background.green, background.blue, background.alpha],
        );

        let on = theme.background(theme.frosted_applets).on;
        let size = f32::from(self.icon_size) * scale;
        paint::dots(
            canvas,
            ((area.width - size) / 2., (area.height - size) / 2.),
            size,
            self.horizontal_dots,
            [on.red, on.green, on.blue, on.alpha],
        );
    }

    fn activate(&mut self, state: &mut GlobalState) {
        let id = self.id.clone();
        let panel_id = self.panel_id;

        state.space.shared.loop_handle.insert_idle(move |state| {
            let Some(seat) = state.server_state.seats.first() else {
                return;
            };
            let c_seat = (seat.client.last_pointer_press.0, seat.client._seat.clone());
            state.space.toggle_overflow_popup(
                panel_id,
                id,
                &state.client_state.compositor_state,
                state.client_state.fractional_scaling_manager.as_ref(),
                state.client_state.viewporter_state.as_ref(),
                &state.client_state.queue_handle,
                &mut state.client_state.xdg_shell_state,
                c_seat,
                false,
            );
        });
    }

    fn interactive(&self) -> bool {
        true
    }
}
