pub const DOCK: (f32, f32) = (368.0, 40.0);
pub const GAP: f32 = 8.0;
/// 面板比胶囊低的距离
pub const DROP: f32 = DOCK.1 + GAP;
pub const CAP_CORNER: f32 = 14.0;
const PAGE_CORNER: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    pub width: f32,
    pub height: f32,
    pub top: f32,
    pub bottom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outline {
    /// 0 为连成一块 1 为完全分开
    pub apart: f32,
    /// 导航和面板合成一块 由导航画底
    pub fused: bool,
    pub dock: Option<Block>,
    pub panel: Block,
}

pub fn outline(width: f32, height: f32, y: f32) -> Outline {
    let apart = ((y - DOCK.1) / GAP).clamp(0.0, 1.0);
    let bottom = CAP_CORNER + (PAGE_CORNER - CAP_CORNER) * (y / DROP).clamp(0.0, 1.0);
    let fused = y > 0.0 && apart == 0.0;
    let dock = if fused {
        Block {
            width,
            height: y + height,
            top: CAP_CORNER,
            bottom,
        }
    } else {
        Block {
            width: width + (DOCK.0 - width) * apart,
            height: DOCK.1,
            top: CAP_CORNER,
            bottom: CAP_CORNER * apart,
        }
    };
    Outline {
        apart,
        fused,
        dock: (y > 0.0).then_some(dock),
        panel: Block {
            width,
            height,
            top: if y > 0.0 {
                PAGE_CORNER * apart
            } else {
                CAP_CORNER
            },
            bottom,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn open_and_at_rest_there_are_two_blocks() {
        let o = outline(480.0, 208.0, DROP);
        let dock = o.dock.unwrap();
        assert!(!o.fused);
        assert_eq!((dock.width, dock.height), DOCK);
        assert_eq!((dock.top, dock.bottom), (14.0, 14.0));
        assert_eq!((o.panel.top, o.panel.bottom), (24.0, 24.0));
    }

    #[test]
    fn blocks_meet_with_no_corner_at_the_seam() {
        let o = outline(420.0, 150.0, DOCK.1 + 1e-4);
        let dock = o.dock.unwrap();
        assert!(near(dock.width, 420.0) && near(dock.bottom, 0.0) && near(o.panel.top, 0.0));
    }

    #[test]
    fn fused_block_covers_the_panel() {
        for y in [40.0, 30.0, 10.0, 0.5] {
            let o = outline(300.0, 100.0, y);
            let dock = o.dock.unwrap();
            assert!(o.fused);
            assert_eq!((dock.width, dock.height), (300.0, y + 100.0));
        }
    }

    #[test]
    fn shape_is_continuous_where_they_meet() {
        let before = outline(420.0, 150.0, DOCK.1 + 1e-4);
        let after = outline(420.0, 150.0, DOCK.1).dock.unwrap();
        let dock = before.dock.unwrap();
        assert!(near(after.width, dock.width) && after.top == dock.top);
        assert!(near(after.bottom, before.panel.bottom));
    }

    #[test]
    fn only_the_capsule_is_left_when_closed() {
        for y in [0.0, -30.0] {
            let o = outline(170.0, 40.0, y);
            assert!(!o.fused && o.dock.is_none());
            assert_eq!((o.panel.top, o.panel.bottom), (14.0, 14.0));
        }
    }
}
