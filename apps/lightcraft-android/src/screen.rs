//! The part of the screen the interface may use: inside the status bar, the navigation bar, the
//! camera cutout and the keyboard.

/// The room the system takes at each edge of the window, in the window's pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// The edges left over around `content` (`[left, top, right, bottom]`) in a `window` of `[width,
/// height]` pixels. While the phone is being folded the two can be of different screens for a
/// moment: an answer that would leave less than a third of the window is of the old screen, and
/// nothing is kept clear until the new one arrives.
pub fn edges(window: [i32; 2], content: [i32; 4]) -> Edges {
    let [width, height] = window;
    let [left, top, right, bottom] = content;
    let fits = left >= 0 && top >= 0 && right <= width && bottom <= height;
    if width <= 0 || height <= 0 || !fits || (right - left) * 3 < width || (bottom - top) * 3 < height {
        return Edges::default();
    }
    Edges { left: left as f32, top: top as f32, right: (width - right) as f32, bottom: (height - bottom) as f32 }
}

impl Edges {
    /// The edges in points of `scale` pixels each, as egui takes them.
    pub fn insets(self, scale: f32) -> egui::SafeAreaInsets {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let mut margin = egui::epaint::MarginF32::ZERO;
        margin.left = self.left / scale;
        margin.right = self.right / scale;
        margin.top = self.top / scale;
        margin.bottom = self.bottom / scale;
        egui::SafeAreaInsets(margin)
    }
}

#[cfg(test)]
mod tests {
    use super::{Edges, edges};

    #[test]
    fn bars_and_the_keyboard_are_kept_clear() {
        let e = edges([1000, 2000], [0, 90, 1000, 1200]);
        assert_eq!((e.top, e.bottom), (90.0, 800.0));
        assert_eq!((e.left, e.right), (0.0, 0.0));
        let insets = e.insets(2.0).0;
        assert!(insets.top < e.top && insets.bottom > insets.top);
    }

    /// Unfolding: the window is already the inner screen while the content area is still the cover's, or the
    /// other way round. Neither may squeeze or overflow the interface.
    #[test]
    fn the_other_screens_area_is_ignored_while_folding() {
        assert_eq!(edges([1248, 1972], [0, 100, 2448, 1848]), Edges::default());
        assert_eq!(edges([2448, 1848], [0, 0, 400, 500]), Edges::default());
        assert_eq!(edges([0, 0], [0, 0, 0, 0]), Edges::default());
    }
}
