//! A rectangle the panel draws itself and places in a [`smithay`] space,
//! next to the windows of its applets.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cosmic_theme::Theme;
use ordered_float::OrderedFloat;
use smithay::backend::allocator::Fourcc;
use smithay::backend::input::{ButtonState, InputTime, KeyState};
use smithay::backend::renderer::element::memory::{
    MemoryRenderBuffer, MemoryRenderBufferRenderElement,
};
use smithay::backend::renderer::element::{AsRenderElements, Kind};
use smithay::backend::renderer::{ImportMem, Renderer};
use smithay::desktop::space::{RenderZindex, SpaceElement};
use smithay::input::Seat;
use smithay::input::keyboard::{KeyboardTarget, KeysymHandle, ModifiersState};
use smithay::input::pointer::{
    AxisFrame, ButtonEvent, GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent,
    GesturePinchEndEvent, GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
    GestureSwipeUpdateEvent, MotionEvent, PointerTarget, RelativeMotionEvent,
};
use smithay::input::touch::{self, FrameMarker, TouchTarget};
use smithay::output::Output;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{
    Buffer as BufferCoords, IsAlive, Logical, Physical, Point, Rectangle, Scale, Serial, Size,
    Transform,
};
use smithay::wayland::seat::WaylandFocus;
use tiny_skia::PixmapMut;

use super::press::{Interaction, Press};
use crate::xdg_shell_wrapper::shared_state::GlobalState;

/// What a [`PanelElement`] shows.
pub trait Program: Send + 'static {
    /// Draws into a transparent canvas of the element's size times `scale`.
    fn paint(
        &self,
        canvas: &mut PixmapMut<'_>,
        theme: &Theme,
        interaction: Interaction,
        scale: f32,
    );

    /// A click or tap landed on the element. Input is still being dispatched,
    /// so anything that touches the seat has to wait until the loop is idle.
    fn activate(&mut self, _state: &mut GlobalState) {}

    /// Whether hovering and pressing change how the element looks.
    fn interactive(&self) -> bool {
        false
    }
}

struct Buffer {
    pixels: MemoryRenderBuffer,
    /// What the buffer shows, `None` if it must be drawn again.
    painted: Option<Interaction>,
}

struct Internal<P> {
    program: P,
    size: Size<i32, Logical>,
    theme: Arc<Theme>,
    outputs: HashSet<Output>,
    /// One buffer per output scale.
    buffers: HashMap<OrderedFloat<f64>, Buffer>,
    press: Press,
    last_touch_frame: Option<FrameMarker>,
    panel_id: usize,
}

fn buffer_size(size: Size<i32, Logical>, scale: f64) -> Size<i32, BufferCoords> {
    size.to_f64().to_buffer(scale, Transform::Normal).to_i32_round()
}

fn new_buffer(size: Size<i32, Logical>, scale: f64) -> Buffer {
    Buffer {
        pixels: MemoryRenderBuffer::new(
            Fourcc::Argb8888,
            buffer_size(size, scale),
            1,
            Transform::Normal,
            None,
        ),
        painted: None,
    }
}

impl<P: Program> Internal<P> {
    fn add_missing_buffers(&mut self) {
        for output in &self.outputs {
            let scale = output.current_scale().fractional_scale();
            self.buffers.entry(OrderedFloat(scale)).or_insert_with(|| new_buffer(self.size, scale));
        }
    }

    /// Applies `change` to the press state, and has the panel redraw if the
    /// element looks different afterwards.
    fn track<R>(&mut self, state: &GlobalState, change: impl FnOnce(&mut Press) -> R) -> R {
        let before = self.press.interaction();
        let result = change(&mut self.press);
        if self.program.interactive() && before != self.press.interaction() {
            let panel_id = self.panel_id;
            state.space.shared.loop_handle.insert_idle(move |state| {
                state.space.element_request_redraw(panel_id);
            });
        }
        result
    }

    fn contains(&self, location: Point<f64, Logical>) -> bool {
        Rectangle::from_size(self.size.to_f64()).contains(location)
    }
}

/// A shared handle to an element. Clones refer to the same element.
pub struct PanelElement<P>(Arc<Mutex<Internal<P>>>);

impl<P: Program> PanelElement<P> {
    pub fn new(
        program: P,
        size: impl Into<Size<i32, Logical>>,
        theme: Arc<Theme>,
        panel_id: usize,
    ) -> Self {
        Self(Arc::new(Mutex::new(Internal {
            program,
            size: size.into(),
            theme,
            outputs: HashSet::new(),
            buffers: HashMap::new(),
            press: Press::default(),
            last_touch_frame: None,
            panel_id,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Internal<P>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn with_program<R>(&self, func: impl FnOnce(&P) -> R) -> R {
        func(&self.lock().program)
    }

    pub fn set_theme(&self, theme: Arc<Theme>) {
        let mut internal = self.lock();
        internal.theme = theme;
        for buffer in internal.buffers.values_mut() {
            buffer.painted = None;
        }
    }
}

impl<P> Clone for PanelElement<P> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<P> fmt::Debug for PanelElement<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PanelElement").field(&Arc::as_ptr(&self.0)).finish()
    }
}

impl<P> PartialEq for PanelElement<P> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<P> Eq for PanelElement<P> {}

impl<P> Hash for PanelElement<P> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

impl<P: Program> PointerTarget<GlobalState> for PanelElement<P> {
    fn enter(&self, _seat: &Seat<GlobalState>, data: &mut GlobalState, event: &MotionEvent) {
        let mut internal = self.lock();
        let inside = internal.contains(event.location);
        internal.track(data, |press| press.pointer_moved(inside));
    }

    fn motion(&self, _seat: &Seat<GlobalState>, data: &mut GlobalState, event: &MotionEvent) {
        let mut internal = self.lock();
        let inside = internal.contains(event.location);
        internal.track(data, |press| press.pointer_moved(inside));
    }

    fn button(&self, _seat: &Seat<GlobalState>, data: &mut GlobalState, event: &ButtonEvent) {
        // BTN_LEFT
        if event.button != 0x110 {
            return;
        }
        let mut internal = self.lock();
        let down = event.state == ButtonState::Pressed;
        if internal.track(data, |press| press.button(down)) {
            internal.program.activate(data);
        }
    }

    fn leave(
        &self,
        _seat: &Seat<GlobalState>,
        data: &mut GlobalState,
        _serial: Serial,
        _time: InputTime,
    ) {
        self.lock().track(data, Press::pointer_left);
    }

    fn relative_motion(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: &RelativeMotionEvent) {
    }

    fn axis(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: AxisFrame) {}

    fn frame(&self, _: &Seat<GlobalState>, _: &mut GlobalState) {}

    fn gesture_swipe_begin(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GestureSwipeBeginEvent,
    ) {
    }

    fn gesture_swipe_update(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GestureSwipeUpdateEvent,
    ) {
    }

    fn gesture_swipe_end(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GestureSwipeEndEvent,
    ) {
    }

    fn gesture_pinch_begin(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GesturePinchBeginEvent,
    ) {
    }

    fn gesture_pinch_update(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GesturePinchUpdateEvent,
    ) {
    }

    fn gesture_pinch_end(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GesturePinchEndEvent,
    ) {
    }

    fn gesture_hold_begin(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GestureHoldBeginEvent,
    ) {
    }

    fn gesture_hold_end(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: &GestureHoldEndEvent,
    ) {
    }
}

// The panel's own elements take no keyboard input.
impl<P: Program> KeyboardTarget<GlobalState> for PanelElement<P> {
    fn enter(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: Vec<KeysymHandle<'_>>,
        _: Serial,
    ) {
    }

    fn leave(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: Serial) {}

    fn key(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: KeysymHandle<'_>,
        _: KeyState,
        _: Serial,
        _: InputTime,
    ) {
    }

    fn modifiers(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: ModifiersState, _: Serial) {}

    fn key_repeat(
        &self,
        _: &Seat<GlobalState>,
        _: &mut GlobalState,
        _: KeysymHandle<'_>,
        _: Serial,
        _: InputTime,
    ) {
    }
}

impl<P: Program> TouchTarget<GlobalState> for PanelElement<P> {
    fn down(&self, _: &Seat<GlobalState>, data: &mut GlobalState, event: &touch::DownEvent) {
        let mut internal = self.lock();
        let inside = internal.contains(event.location);
        internal.track(data, |press| press.finger_down(event.slot.into(), inside));
    }

    fn up(&self, _: &Seat<GlobalState>, data: &mut GlobalState, event: &touch::UpEvent) {
        let mut internal = self.lock();
        if internal.track(data, |press| press.finger_up(event.slot.into())) {
            internal.program.activate(data);
        }
    }

    fn motion(&self, _: &Seat<GlobalState>, data: &mut GlobalState, event: &touch::MotionEvent) {
        let mut internal = self.lock();
        let inside = internal.contains(event.location);
        internal.track(data, |press| press.finger_moved(event.slot.into(), inside));
    }

    fn frame(&self, _: &Seat<GlobalState>, _: &mut GlobalState, frame: FrameMarker) {
        self.lock().last_touch_frame = Some(frame);
    }

    fn cancel(&self, _: &Seat<GlobalState>, data: &mut GlobalState, frame: FrameMarker) {
        let mut internal = self.lock();
        internal.last_touch_frame = Some(frame);
        internal.track(data, Press::touch_cancelled);
    }

    fn shape(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: &touch::ShapeEvent) {}

    fn orientation(&self, _: &Seat<GlobalState>, _: &mut GlobalState, _: &touch::OrientationEvent) {
    }

    fn last_frame(&self, _: &Seat<GlobalState>, _: &mut GlobalState) -> Option<FrameMarker> {
        self.lock().last_touch_frame
    }
}

impl<P: Program> IsAlive for PanelElement<P> {
    fn alive(&self) -> bool {
        true
    }
}

impl<P: Program> WaylandFocus for PanelElement<P> {
    fn wl_surface(&self) -> Option<std::borrow::Cow<'_, WlSurface>> {
        None
    }
}

impl<P: Program> SpaceElement for PanelElement<P> {
    fn bbox(&self) -> Rectangle<i32, Logical> {
        Rectangle::from_size(self.lock().size)
    }

    fn is_in_input_region(&self, _point: &Point<f64, Logical>) -> bool {
        true
    }

    fn set_activate(&self, _activated: bool) {}

    fn output_enter(&self, output: &Output, _overlap: Rectangle<i32, Logical>) {
        let mut internal = self.lock();
        internal.outputs.insert(output.clone());
        internal.add_missing_buffers();
    }

    fn output_leave(&self, output: &Output) {
        self.lock().outputs.remove(output);
        self.refresh();
    }

    fn z_index(&self) -> u8 {
        RenderZindex::Shell as u8
    }

    fn refresh(&self) {
        let mut internal = self.lock();
        let internal = &mut *internal;
        internal.buffers.retain(|scale, _| {
            internal.outputs.iter().any(|o| o.current_scale().fractional_scale() == **scale)
        });
        internal.add_missing_buffers();
    }
}

impl<P, R> AsRenderElements<R> for PanelElement<P>
where
    P: Program,
    R: Renderer + ImportMem,
    R::TextureId: 'static + Clone + Send,
{
    type RenderElement = MemoryRenderBufferRenderElement<R>;

    fn render_elements<C: From<Self::RenderElement>>(
        &self,
        renderer: &mut R,
        location: Point<i32, Physical>,
        scale: Scale<f64>,
        alpha: f32,
    ) -> Vec<C> {
        let mut internal = self.lock();
        let internal = &mut *internal;
        let interaction = if internal.program.interactive() {
            internal.press.interaction()
        } else {
            Interaction::default()
        };
        let Some(buffer) = internal.buffers.get_mut(&OrderedFloat(scale.x)) else {
            return Vec::new();
        };
        let size = buffer_size(internal.size, scale.x);

        if buffer.painted != Some(interaction) && size.w > 0 && size.h > 0 {
            let program = &internal.program;
            let theme = &internal.theme;
            let drawn = buffer.pixels.render().draw(|bytes| {
                let Some(mut canvas) = PixmapMut::from_bytes(bytes, size.w as u32, size.h as u32)
                else {
                    return Err(());
                };
                canvas.fill(tiny_skia::Color::TRANSPARENT);
                program.paint(&mut canvas, theme, interaction, scale.x as f32);
                Ok(vec![Rectangle::from_size(size)])
            });
            if drawn.is_ok() {
                buffer.painted = Some(interaction);
            }
        }

        // The buffer is already in output pixels, so it is shown one to one.
        MemoryRenderBufferRenderElement::from_buffer(
            renderer,
            location.to_f64(),
            &buffer.pixels,
            Some(alpha),
            Some(Rectangle::from_size(
                size.to_f64().to_logical(1., Transform::Normal).to_i32_round(),
            )),
            Some(size.to_logical(1, Transform::Normal)),
            Kind::Unspecified,
        )
        .map(|element| vec![C::from(element)])
        .unwrap_or_default()
    }
}
