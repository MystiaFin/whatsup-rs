use iced::{Size, Vector};

const LARGEST: f32 = 6.0;
// what a click does
const CLICKED: f32 = 2.5;

// how a picture stands in the viewer, 1 shows all of it
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub scale: f32,
    // from the middle of the viewer to the middle of the picture
    pub offset: Vector,
}

impl Default for Zoom {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: Vector::ZERO,
        }
    }
}

impl Zoom {
    pub fn is_close(self) -> bool {
        self.scale > 1.0
    }

    // what lies below the pointer stays there. counted from the middle, like the offset
    pub fn scaled(self, factor: f32, pointer: Vector) -> Self {
        let scale = (self.scale * factor).clamp(1.0, LARGEST);

        if scale == 1.0 {
            return Self::default();
        }

        let growth = scale / self.scale;

        Self {
            scale,
            offset: pointer - (pointer - self.offset) * growth,
        }
    }

    pub fn toggled(self, pointer: Vector) -> Self {
        if self.is_close() {
            return Self::default();
        }

        self.scaled(CLICKED, pointer)
    }

    // an edge of the picture never leaves the edge of the viewer for the middle
    pub fn kept_inside(self, picture: Size, viewer: Size) -> Self {
        let reach_across = f32::max(picture.width * self.scale - viewer.width, 0.0) / 2.0;
        let reach_down = f32::max(picture.height * self.scale - viewer.height, 0.0) / 2.0;

        Self {
            offset: Vector::new(
                self.offset.x.clamp(-reach_across, reach_across),
                self.offset.y.clamp(-reach_down, reach_down),
            ),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_below_the_pointer_stays() {
        let pointer = Vector::new(100.0, -50.0);
        let zoom = Zoom::default().scaled(2.0, pointer);

        // a place in the picture is shown at offset + place * scale
        assert_eq!(zoom.offset + pointer * zoom.scale, pointer);

        assert_eq!(zoom.scaled(0.1, pointer), Zoom::default());
        assert_eq!(zoom.toggled(pointer), Zoom::default());
        assert_eq!(zoom.scaled(100.0, pointer).scale, LARGEST);
    }

    #[test]
    fn a_picture_cannot_be_dragged_away() {
        let zoom = Zoom {
            scale: 2.0,
            offset: Vector::new(500.0, -500.0),
        };
        let kept = zoom.kept_inside(Size::new(100.0, 60.0), Size::new(150.0, 150.0));

        assert_eq!(kept.offset, Vector::new(25.0, 0.0));
    }
}
