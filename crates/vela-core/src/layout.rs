use crate::ipc::LayoutMode;

pub const TOOLBAR_HEIGHT: f64 = 44.0;
pub const TABBAR_HEIGHT: f64 = 38.0;
pub const SIDEBAR_WIDTH: f64 = 240.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Computes the child WebView viewport rectangle inside the main window,
/// keeping the Shell UI chrome (toolbar, tab bar, or sidebar) uncovered.
pub fn compute_viewport_rect(
    window_width: f64,
    window_height: f64,
    layout: LayoutMode,
    sidebar_collapsed: bool,
) -> ViewportRect {
    let w = if window_width.is_finite() {
        window_width.max(0.0)
    } else {
        0.0
    };
    let h = if window_height.is_finite() {
        window_height.max(0.0)
    } else {
        0.0
    };

    match layout {
        LayoutMode::Vertical => {
            let x = if sidebar_collapsed { 0.0 } else { SIDEBAR_WIDTH }.min(w);
            let y = TOOLBAR_HEIGHT.min(h);
            ViewportRect {
                x,
                y,
                width: (w - x).max(0.0),
                height: (h - y).max(0.0),
            }
        }
        LayoutMode::Horizontal => {
            let y = (TOOLBAR_HEIGHT + TABBAR_HEIGHT).min(h);
            ViewportRect {
                x: 0.0,
                y,
                width: w,
                height: (h - y).max(0.0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_layout_with_open_and_collapsed_sidebar() {
        let open = compute_viewport_rect(1280.0, 800.0, LayoutMode::Vertical, false);
        assert_eq!(
            open,
            ViewportRect {
                x: 240.0,
                y: 44.0,
                width: 1040.0,
                height: 756.0,
            }
        );

        let collapsed = compute_viewport_rect(1280.0, 800.0, LayoutMode::Vertical, true);
        assert_eq!(
            collapsed,
            ViewportRect {
                x: 0.0,
                y: 44.0,
                width: 1280.0,
                height: 756.0,
            }
        );
    }

    #[test]
    fn horizontal_layout_ignores_sidebar_collapsed() {
        let rect = compute_viewport_rect(1280.0, 800.0, LayoutMode::Horizontal, false);
        assert_eq!(
            rect,
            ViewportRect {
                x: 0.0,
                y: 82.0,
                width: 1280.0,
                height: 718.0,
            }
        );
    }

    #[test]
    fn clamps_to_zero_on_tiny_or_invalid_dimensions() {
        let tiny = compute_viewport_rect(100.0, 20.0, LayoutMode::Vertical, false);
        assert_eq!(tiny.width, 0.0);
        assert_eq!(tiny.height, 0.0);

        let nan = compute_viewport_rect(f64::NAN, -50.0, LayoutMode::Horizontal, false);
        assert_eq!(
            nan,
            ViewportRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            }
        );
    }
}
