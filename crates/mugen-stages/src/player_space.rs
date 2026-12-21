//! [`PlayerSpace`]: where game units land on the output, for what stands on a stage.

use mugen_geometry::{GameVector, LocalScale, StageSpace, Vec2};

use crate::CameraView;

/// How positions in game units become output pixels, on a stage. The output is as wide
/// as the game, so one game unit is one output pixel, and only the stage's cuts and the
/// camera move things.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlayerSpace {
    /// `GameWidth`.
    pub game_width: u32,
    /// What the stage's coordinates are worth in game units.
    pub stage_scale: LocalScale<StageSpace>,
    /// Where the stage's floor is, in game units from its top, as `zoffset` puts it: not rounded
    /// to a whole game unit. Follows Ikemen-GO.
    pub floor: f64,
    /// Where the top of the stage is on the output.
    pub top: f64,
}

impl PlayerSpace {
    /// A position in game units, from the middle of the stage and the floor, seen as `view`
    /// says: across, `view.scale` times as far from where the camera looks, about the middle of
    /// the screen; down, its height times `view.scale` less the camera's height times
    /// `view.zoom`, from where the floor is shown. Then moved up and left by the `Zoom`
    /// controller's close-up ([`CameraView::pan`]).
    pub fn to_output(&self, position: GameVector, view: &CameraView) -> Vec2 {
        let scale = view.scale as f64;
        let camera = view.position;
        let floor = self.floor_on_screen_in(view);
        Vec2::new(
            ((position.x - camera.x) * scale + self.game_width as f64 / 2.0 - view.pan.x as f64) as f32,
            (position.y * scale + floor - camera.y * view.zoom as f64 - view.pan.y as f64) as f32,
        )
    }

    /// A position on the output, in game units from its top left corner, back on the stage as
    /// `view` sees it: what [`to_output`](Self::to_output) turns into it.
    pub fn to_stage(&self, on_output: GameVector, view: &CameraView) -> GameVector {
        let scale = view.scale as f64;
        let camera = view.position;
        let floor = self.floor_on_screen_in(view);
        GameVector::new(
            (on_output.x + view.pan.x as f64 - self.game_width as f64 / 2.0) / scale + camera.x,
            (on_output.y + view.pan.y as f64 + camera.y * view.zoom as f64 - floor) / scale,
        )
    }

    /// Where the floor is shown, in game units from the top of the output, where `zoffset`
    /// puts it.
    pub fn floor_on_screen(&self) -> f64 {
        self.top + self.floor
    }

    /// Where the floor is shown with `view`: moved by the element `zoffsetlink` follows.
    pub fn floor_on_screen_in(&self, view: &CameraView) -> f64 {
        self.floor_on_screen() + view.floor_shift
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stage of 320 in a game of 320, its floor 200 down, its top 10 above the screen's.
    fn space() -> PlayerSpace {
        PlayerSpace {
            game_width: 320,
            stage_scale: LocalScale::new(320, 320),
            floor: 200.0,
            top: -10.0,
        }
    }

    fn view(position: GameVector, zoom: f32, scale: f32, pan: Vec2) -> CameraView {
        CameraView {
            position,
            zoom,
            scale,
            pan,
            floor_shift: 3.0,
        }
    }

    #[test]
    fn positions_go_about_the_middle_and_the_floor_and_come_back() {
        let space = space();
        let plain = view(GameVector::new(30.0, -20.0), 1.0, 1.0, Vec2::ZERO);
        let on_the_floor = space.to_output(GameVector::new(30.0, 0.0), &plain);
        assert_eq!(
            on_the_floor,
            Vec2::new(160.0, 193.0 + 20.0),
            "where the camera looks, the floor moved"
        );
        let zoomed = view(GameVector::new(30.0, -20.0), 0.5, 1.5, Vec2::new(12.0, -7.0));
        for view in [plain, zoomed] {
            let position = GameVector::new(-45.0, -60.0);
            let drawn = space.to_output(position, &view);
            let back = space.to_stage(GameVector::new(drawn.x as f64, drawn.y as f64), &view);
            assert!(
                (back.x - position.x).abs() < 1e-3 && (back.y - position.y).abs() < 1e-3,
                "{back:?}"
            );
        }
    }
}
