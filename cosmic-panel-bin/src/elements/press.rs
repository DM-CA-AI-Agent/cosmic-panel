//! Tracks hovering and clicking on an element the panel draws itself.
//!
//! A click or tap counts when it starts and ends on the element.

/// How an element should currently look.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Interaction {
    pub hovered: bool,
    pub pressed: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct Press {
    /// Whether the pointer is over the element.
    pointer_inside: bool,
    button_down: bool,
    /// Slot of the finger that went down on the element, and whether it is
    /// still over it.
    touch: Option<(i32, bool)>,
}

impl Press {
    pub fn interaction(&self) -> Interaction {
        let touching = matches!(self.touch, Some((_, true)));
        Interaction {
            hovered: self.pointer_inside,
            pressed: (self.button_down && self.pointer_inside) || touching,
        }
    }

    pub fn pointer_moved(&mut self, inside: bool) {
        self.pointer_inside = inside;
    }

    pub fn pointer_left(&mut self) {
        self.pointer_inside = false;
        self.button_down = false;
    }

    /// Returns true if this completes a click.
    pub fn button(&mut self, down: bool) -> bool {
        let clicked = !down && self.button_down && self.pointer_inside;
        self.button_down = down && self.pointer_inside;
        clicked
    }

    pub fn finger_down(&mut self, slot: i32, inside: bool) {
        if self.touch.is_none() && inside {
            self.touch = Some((slot, true));
        }
    }

    pub fn finger_moved(&mut self, slot: i32, inside: bool) {
        if let Some((_, over)) = self.touch.as_mut().filter(|(s, _)| *s == slot) {
            *over = inside;
        }
    }

    /// Returns true if this completes a tap.
    pub fn finger_up(&mut self, slot: i32) -> bool {
        match self.touch {
            Some((s, over)) if s == slot => {
                self.touch = None;
                over
            },
            _ => false,
        }
    }

    pub fn touch_cancelled(&mut self) {
        self.touch = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_and_release_inside_is_a_click() {
        let mut press = Press::default();
        press.pointer_moved(true);
        assert!(!press.button(true));
        assert!(press.interaction().pressed);
        assert!(press.button(false));
        assert!(!press.interaction().pressed);
    }

    #[test]
    fn dragging_off_before_releasing_is_not_a_click() {
        let mut press = Press::default();
        press.pointer_moved(true);
        press.button(true);
        press.pointer_moved(false);
        assert!(!press.interaction().pressed);
        assert!(!press.button(false));
    }

    #[test]
    fn a_release_without_a_press_is_not_a_click() {
        let mut press = Press::default();
        press.pointer_moved(true);
        assert!(!press.button(false));
        press.button(true);
        press.pointer_left();
        press.pointer_moved(true);
        assert!(!press.button(false));
    }

    #[test]
    fn a_tap_counts_only_for_the_finger_that_started_it() {
        let mut press = Press::default();
        press.finger_down(1, true);
        press.finger_down(2, true);
        assert!(!press.finger_up(2));
        assert!(press.interaction().pressed);
        assert!(press.finger_up(1));
    }

    #[test]
    fn sliding_off_or_cancelling_a_touch_is_not_a_tap() {
        let mut press = Press::default();
        press.finger_down(0, true);
        press.finger_moved(0, false);
        assert!(!press.finger_up(0));
        press.finger_down(0, true);
        press.touch_cancelled();
        assert!(!press.finger_up(0));
    }
}
