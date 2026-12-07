//! Scroll position of a list and the pending "scroll this row into view"
//! requests. Replaces `UniformListScrollHandle` / `ScrollHandle` on the model
//! side: the model sets a request, the view honours it on its next frame.

/// Where a revealed row lands in the viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Scroll only as far as needed to show it.
    #[default]
    Nearest,
    Top,
    Center,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RevealRequest {
    pub row: usize,
    pub align: Align,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ScrollModel {
    /// Pixels from the top of the content (the view clamps it).
    pub offset: f32,
    pub request: Option<RevealRequest>,
}

impl ScrollModel {
    pub fn scroll_by(&mut self, delta: f32) {
        self.offset = (self.offset + delta).max(0.0);
        self.request = None;
    }

    pub fn scroll_to(&mut self, offset: f32) {
        self.offset = offset.max(0.0);
        self.request = None;
    }

    pub fn reveal(&mut self, row: usize, align: Align) {
        self.request = Some(RevealRequest { row, align });
    }

    /// The request the view must honour; the newest one wins.
    pub fn take_request(&mut self) -> Option<RevealRequest> {
        self.request.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offset_never_goes_negative_and_manual_scroll_drops_a_request() {
        let mut s = ScrollModel::default();
        s.scroll_by(-5.0);
        assert_eq!(s.offset, 0.0);
        s.reveal(3, Align::Center);
        s.scroll_by(10.0);
        assert_eq!(s.offset, 10.0);
        assert_eq!(s.take_request(), None);
    }

    #[test]
    fn the_newest_request_wins_and_is_taken_once() {
        let mut s = ScrollModel::default();
        s.reveal(1, Align::Top);
        s.reveal(2, Align::Nearest);
        assert_eq!(s.take_request(), Some(RevealRequest { row: 2, align: Align::Nearest }));
        assert_eq!(s.take_request(), None);
    }
}
