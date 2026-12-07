//! Where a view is on screen, as plain numbers. The view writes it (the
//! GPUI app wrote `Bounds<Pixels>` cells while painting); the model reads it
//! to turn a pointer position into a row.

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    /// `p` relative to the top left corner of the rectangle.
    pub fn local(&self, p: Point) -> Point {
        Point::new(p.x - self.x, p.y - self.y)
    }
}

/// The part of a list the view shows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Viewport {
    pub bounds: Rect,
    pub rows_in_view: usize,
    pub first_row: usize,
}

impl Viewport {
    /// The row under a window position, given the height of a row; `None`
    /// outside the viewport.
    pub fn row_at(&self, p: Point, row_height: f32) -> Option<usize> {
        if row_height <= 0.0 || !self.bounds.contains(p) {
            return None;
        }
        Some(self.first_row + (self.bounds.local(p).y / row_height) as usize)
    }

    /// The rows from the first one on screen, `rows_in_view` of them.
    pub fn rows(&self) -> std::ops::Range<usize> {
        self.first_row..self.first_row + self.rows_in_view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_under_a_point() {
        let vp = Viewport { bounds: Rect::new(10.0, 20.0, 100.0, 60.0), rows_in_view: 3, first_row: 7 };
        assert_eq!(vp.row_at(Point::new(15.0, 21.0), 20.0), Some(7));
        assert_eq!(vp.row_at(Point::new(15.0, 65.0), 20.0), Some(9));
        assert_eq!(vp.row_at(Point::new(5.0, 30.0), 20.0), None);
        assert_eq!(vp.row_at(Point::new(15.0, 80.0), 20.0), None);
        assert_eq!(vp.rows(), 7..10);
    }

    #[test]
    fn local_point() {
        let r = Rect::new(10.0, 20.0, 5.0, 5.0);
        assert_eq!(r.local(Point::new(12.0, 23.0)), Point::new(2.0, 3.0));
    }
}
