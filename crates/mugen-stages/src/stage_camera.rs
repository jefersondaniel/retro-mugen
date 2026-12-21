//! [`StageCamera`]: a stage's `[Camera]` section.

use mugen_geometry::{IVec2, LocalScale, StageSpace};
use mugen_text::{TextSection, ValueSource};

/// `tension` when it isn't given.
const DEFAULT_TENSION: i32 = 50;
/// `verticalfollow` when it isn't given.
const DEFAULT_VERTICAL_FOLLOW: f32 = 0.2;
/// `boundleft` and `boundright` when they aren't given: the camera doesn't go sideways. Follows
/// Ikemen-GO.
const DEFAULT_HORIZONTAL_BOUND: i32 = 0;
/// `boundhigh` when it isn't given: the camera doesn't go up. Follows Ikemen-GO.
const DEFAULT_BOUND_HIGH: i32 = 0;
/// `startzoom`, `zoomin` and `zoomout` when they aren't given: the camera shows the stage at its
/// own size.
pub const UNZOOMED: f32 = 1.0;
/// `cutlow` when it isn't given is worked out from the stage: what is below its
/// floor, less this part of its height.
const CUT_LOW_MARGIN_DIVISOR: f32 = 20.0;

/// How the camera follows players up and down, its lengths in the units of whoever holds it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HeightFollowing {
    /// `verticalfollow`: it goes this share of the way to the highest player.
    Share(f32),
    /// `tensionhigh` and `tensionlow`: it keeps this much free above the highest player and below
    /// the lowest, zooming out for it.
    Tensions { high: f32, low: f32 },
}

impl HeightFollowing {
    /// Follows Ikemen-GO: a stage that writes `tensionlow`, or a `verticalfollow` below 0, follows
    /// by tensions, and `tensionhigh` counts only beside `tensionlow`.
    fn from_section(section: &TextSection) -> Self {
        if section.has("tensionlow") {
            return Self::Tensions {
                high: section.get_or("tensionhigh", 0) as f32,
                low: section.get_or("tensionlow", 0) as f32,
            };
        }
        let share = section.get_or("verticalfollow", DEFAULT_VERTICAL_FOLLOW);
        if share < 0.0 {
            Self::Tensions { high: 0.0, low: 0.0 }
        } else {
            Self::Share(share)
        }
    }
}

/// `zoomout` as written, if the stage has a size at it: our own rule, as a camera can't show a
/// stage at a scale of 0 or less, which Ikemen-GO doesn't look at.
fn valid_zoom_out(written: f32) -> Option<f32> {
    (written > 0.0).then_some(written)
}

/// A stage's `[Camera]`: where the camera starts, how far it goes, how it follows
/// players, what is left off when the output's shape isn't the stage's, and how far past
/// its top and bottom it may show.
#[derive(Clone, PartialEq, Debug)]
pub struct StageCamera {
    pub start: IVec2,
    pub bound_left: i32,
    pub bound_right: i32,
    pub bound_high: i32,
    pub bound_low: i32,
    pub height_following: HeightFollowing,
    pub tension: i32,
    pub floor_tension: i32,
    pub overdraw_high: i32,
    pub overdraw_low: i32,
    pub cut_high: i32,
    pub cut_low: i32,
    pub start_zoom: f32,
    pub zoom_in: f32,
    pub zoom_out: f32,
}

/// How much is left off at each end of the stage's height, in game units. Negative when the
/// output shows more than the stage's height: the stage then starts lower than the output's top.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CameraCrop {
    pub top: f32,
    pub bottom: f32,
}

/// An edge of the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ScreenEdge {
    Top,
    Bottom,
}

/// The black drawn over a stage's back layer along an edge of the screen, past the
/// stage's top or bottom.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OverdrawFill {
    pub edge: ScreenEdge,
    /// How much is covered, from the edge, in game units: rounded down at the top and up at the
    /// bottom. Follows Ikemen-GO, which rounds them so in output pixels.
    pub height: u32,
}

impl StageCamera {
    /// Reads `[Camera]`. `stage_height` and `floor`, where the floor is from the stage's top
    /// once `zoffsetlink` has moved it, give `cutlow` its default.
    pub fn from_section(section: &TextSection, stage_height: i32, floor: i32) -> Self {
        let zoom_out = valid_zoom_out(section.get_or("zoomout", UNZOOMED)).unwrap_or(UNZOOMED);
        Self {
            start: IVec2::new(section.get_or("startx", 0), section.get_or("starty", 0)),
            bound_left: section.get_or("boundleft", DEFAULT_HORIZONTAL_BOUND),
            bound_right: section.get_or("boundright", DEFAULT_HORIZONTAL_BOUND),
            bound_high: section.get_or("boundhigh", DEFAULT_BOUND_HIGH),
            bound_low: section.get_or("boundlow", 0),
            height_following: HeightFollowing::from_section(section),
            tension: section.get_or("tension", DEFAULT_TENSION),
            floor_tension: section.get_or("floortension", 0),
            overdraw_high: section.get_or("overdrawhigh", 0),
            overdraw_low: section.get_or("overdrawlow", 0),
            cut_high: section.get_or("cuthigh", 0),
            cut_low: read_cut_low(section, stage_height, floor),
            start_zoom: section.get_or("startzoom", UNZOOMED),
            zoom_in: section.get_or("zoomin", UNZOOMED).max(zoom_out),
            zoom_out,
        }
    }

    /// Whether the stage's own keys make its camera zoom: any of `startzoom`, `zoomin` and
    /// `zoomout` other than 1.
    pub fn zooms(&self) -> bool {
        [self.start_zoom, self.zoom_in, self.zoom_out]
            .iter()
            .any(|zoom| *zoom != UNZOOMED)
    }

    /// The camera with `mugen.cfg`'s `[Misc] ForceStageZoomout`, `forced`, applied for a fight:
    /// a stage whose `zoomin` and `zoomout` are both 1 zooms out as far as `forced` says, and
    /// one that writes either otherwise keeps its own. A `zoomin` written under its `zoomout` is
    /// read as its `zoomout`, so a stage that writes it under 1 is taken as one of 1. `None`
    /// and one of 0 or less force nothing. Follows the stock `mugen.cfg`'s description and Ikemen-GO.
    pub fn force_zoom_out(&mut self, forced: Option<f32>) {
        let Some(forced) = forced.and_then(valid_zoom_out) else {
            return;
        };
        if self.zoom_in != UNZOOMED || self.zoom_out != UNZOOMED {
            return;
        }
        self.zoom_out = forced;
        self.zoom_in = self.zoom_in.max(self.zoom_out);
    }

    /// What is left off a stage `stage_height` high, in its coordinates worth `scale`, when the
    /// output shows `shown_height` game units of it. Follows Ikemen-GO, in game units, with the
    /// stage's height and its cuts rounded up to whole game units first. A taller stage loses
    /// `cuthigh` and `cutlow` in their proportion, and no more than `cutlow` at the bottom; with
    /// neither, it all goes at the top. A shorter one is centred, showing no more than
    /// `overdrawlow` below itself.
    pub fn crop(&self, scale: LocalScale<StageSpace>, stage_height: u32, shown_height: u32) -> CameraCrop {
        let in_game = |length: f64| scale.length_to_game(length) as f32;
        let hidden = in_game(f64::from(stage_height)).ceil() - shown_height as f32;
        let top = if hidden < 0.0 {
            (hidden + (-hidden * 0.5).min(in_game(f64::from(self.overdraw_low)))).min(0.0)
        } else if hidden > 0.0 && self.cut_high.saturating_add(self.cut_low) > 0 {
            let cut_high = in_game(f64::from(self.cut_high)).ceil();
            let cut_low = in_game(f64::from(self.cut_low)).ceil();
            let share = cut_high * hidden / (cut_high + cut_low);
            // Ikemen-GO holds the bottom to `cutlow` in the stage's units; here it is in game
            // units, as the rest of the split is.
            if hidden - share <= cut_low {
                share
            } else {
                hidden - cut_low
            }
        } else {
            hidden.max(0.0)
        };
        CameraCrop {
            top,
            bottom: hidden - top,
        }
    }

    /// What hides the stage's back layer where a shake moves it, or a stage shorter than the
    /// screen leaves room, past its top by more than `overdrawhigh` or past its bottom by more
    /// than `overdrawlow`, in its coordinates worth `scale`. `shake` is how far the stage is moved
    /// up, in game units, and `crop` what [`StageCamera::crop`] gave: what it leaves off shows
    /// before any black does. Follows Ikemen-GO, where a negative overdraw counts as none. When
    /// both edges need it, which only a shorter stage can, the one with more to cover has it: a
    /// rule of our own.
    pub fn overdraw_fill(&self, scale: LocalScale<StageSpace>, crop: CameraCrop, shake: f64) -> Option<OverdrawFill> {
        let in_game = |length: i32| scale.length_to_game(f64::from(length.max(0))) as f32;
        let shake = shake as f32;
        let top = (-crop.top - in_game(self.overdraw_high) - shake).max(0.0).floor();
        let bottom = (shake - crop.bottom - in_game(self.overdraw_low)).max(0.0).ceil();
        let (edge, height) = if top >= bottom {
            (ScreenEdge::Top, top)
        } else {
            (ScreenEdge::Bottom, bottom)
        };
        (height > 0.0).then_some(OverdrawFill {
            edge,
            height: height as u32,
        })
    }
}

/// `cutlow` as written, a negative one too. When it isn't, what is below `floor` on a stage
/// `stage_height` high, less a part of its height, cut toward zero to a whole number. Follows
/// Ikemen-GO.
fn read_cut_low(section: &TextSection, stage_height: i32, floor: i32) -> i32 {
    section.get("cutlow").unwrap_or_else(|| {
        let below_floor = (stage_height - floor) as f32;
        (below_floor - stage_height as f32 / CUT_LOW_MARGIN_DIVISOR) as i32
    })
}

#[cfg(test)]
mod tests {
    use mugen_text::TextFile;

    use super::*;

    /// A stage whose coordinates are game units.
    fn one_to_one() -> LocalScale<StageSpace> {
        LocalScale::new(320, 320)
    }

    fn camera(keys: &str) -> StageCamera {
        let file = TextFile::parse(&format!("[Camera]\n{keys}"));
        StageCamera::from_section(file.section("Camera").unwrap(), 240, 190)
    }

    fn crop(top: f32, bottom: f32) -> CameraCrop {
        CameraCrop { top, bottom }
    }

    #[test]
    fn reads_defaults_and_keeps_zoom_in_above_zoom_out() {
        let defaults = camera("");
        assert_eq!(
            (defaults.bound_left, defaults.bound_right),
            (0, 0),
            "it doesn't go sideways"
        );
        assert_eq!(defaults.bound_high, DEFAULT_BOUND_HIGH);
        assert_eq!(defaults.tension, DEFAULT_TENSION);
        assert_eq!(
            defaults.height_following,
            HeightFollowing::Share(DEFAULT_VERTICAL_FOLLOW)
        );
        assert_eq!(
            defaults.cut_low,
            50 - 12,
            "what is below the floor, less a twentieth of 240"
        );
        assert_eq!(camera("cutlow = -5\n").cut_low, -5, "a written one stays");
        let zooms = camera("zoomin = .5\nzoomout = .8\n");
        assert_eq!((zooms.zoom_in, zooms.zoom_out), (0.8, 0.8));
        for no_size in ["0", "-1", "-0.5"] {
            let camera = camera(&format!("zoomout = {no_size}\n"));
            assert_eq!(camera.zoom_out, UNZOOMED, "{no_size} is no size to show a stage at");
        }
        assert!(!defaults.zooms());
        assert!(zooms.zooms());
        assert!(camera("startzoom = 1.2\n").zooms());
    }

    #[test]
    fn a_stage_follows_by_its_tensions_once_it_writes_tensionlow() {
        let following = |keys: &str| camera(keys).height_following;
        let by_default = HeightFollowing::Share(DEFAULT_VERTICAL_FOLLOW);
        let tensions = |high: f32, low: f32| HeightFollowing::Tensions { high, low };
        assert_eq!(following("tensionhigh = 40\n"), by_default, "read only with tensionlow");
        assert_eq!(following("tensionhigh = 40\ntensionlow = 20\n"), tensions(40.0, 20.0));
        assert_eq!(following("tensionlow = 20\n"), tensions(0.0, 20.0));
        assert_eq!(
            following("tensionlow = 20\nverticalfollow = .5\n"),
            tensions(0.0, 20.0),
            "whatever share it writes beside it"
        );
        assert_eq!(following("verticalfollow = .5\n"), HeightFollowing::Share(0.5));
        assert_eq!(following("verticalfollow = 0\n"), HeightFollowing::Share(0.0));
        assert_eq!(
            following("verticalfollow = -1\n"),
            tensions(0.0, 0.0),
            "no share of the way"
        );
    }

    #[test]
    fn a_forced_zoomout_reaches_only_stages_that_zoom_neither_way() {
        let forced = |keys: &str, zoom: Option<f32>| {
            let mut camera = camera(keys);
            camera.force_zoom_out(zoom);
            (camera.zoom_in, camera.zoom_out)
        };
        assert_eq!(forced("", Some(0.75)), (UNZOOMED, 0.75), "zoomin and zoomout both 1");
        assert_eq!(
            forced("zoomout = 1\nzoomin = 1\n", Some(0.75)),
            (UNZOOMED, 0.75),
            "written as 1"
        );
        assert_eq!(forced("zoomout = .8\n", Some(0.75)), (UNZOOMED, 0.8), "its own zoomout");
        assert_eq!(forced("zoomin = 1.2\n", Some(0.75)), (1.2, UNZOOMED), "its own zoomin");
        assert_eq!(forced("", None), (UNZOOMED, UNZOOMED), "nothing forced");
        let mut camera = camera("");
        camera.force_zoom_out(Some(0.75));
        assert!(camera.zooms(), "its camera zooms once forced");
    }

    #[test]
    fn a_taller_stage_loses_its_cuts_in_proportion() {
        let cuts = camera("cuthigh = 35\ncutlow = 25\n");
        assert_eq!(cuts.crop(one_to_one(), 240, 180), crop(35.0, 25.0));
        let share = 35.0_f32 * 40.0 / 60.0;
        assert_eq!(
            cuts.crop(one_to_one(), 240, 200),
            crop(share, 40.0 - share),
            "a split that isn't whole stays as it is"
        );
        assert_eq!(cuts.crop(one_to_one(), 240, 240), crop(0.0, 0.0));
    }

    #[test]
    fn the_split_is_in_game_units_with_the_cuts_rounded_up() {
        let cuts = camera("cuthigh = 3\ncutlow = 1\n");
        // 427 wide in a game 1280 wide: the stage is 719.4 game units high, 720 rounded up, and
        // the cuts 9 and 3 rounded up from 8.99 and 2.99. Showing 714, 6 is hidden: 4.5 at the
        // top and 1.5 at the bottom.
        let scale = LocalScale::new(1280, 427);
        assert_eq!(cuts.crop(scale, 240, 714), crop(4.5, 1.5));
    }

    #[test]
    fn no_more_than_cut_low_goes_at_the_bottom() {
        let cuts = camera("cuthigh = 0\ncutlow = 10\n");
        assert_eq!(cuts.crop(one_to_one(), 240, 180), crop(50.0, 10.0));
        let none = camera("cuthigh = 0\ncutlow = 0\n");
        assert_eq!(none.crop(one_to_one(), 240, 180), crop(60.0, 0.0));
    }

    #[test]
    fn a_shake_shows_black_past_the_overdraw_and_a_short_stage_above_itself() {
        let overdraw = camera("overdrawhigh = 4\noverdrawlow = 6\n");
        let fill = |crop: CameraCrop, shake: f64| overdraw.overdraw_fill(one_to_one(), crop, shake);
        let whole = crop(0.0, 0.0);
        assert_eq!(fill(whole, 0.0), None);
        assert_eq!(fill(whole, -4.0), None, "moved down no more than overdrawhigh");
        let top = |height| {
            Some(OverdrawFill {
                edge: ScreenEdge::Top,
                height,
            })
        };
        let bottom = |height| {
            Some(OverdrawFill {
                edge: ScreenEdge::Bottom,
                height,
            })
        };
        assert_eq!(fill(whole, -10.5), top(6), "down past it: rounded down at the top");
        assert_eq!(
            fill(whole, 9.5),
            bottom(4),
            "up past overdrawlow: rounded up at the bottom"
        );
        let cut = crop(35.0, 25.0);
        assert_eq!(fill(cut, -30.0), None, "what is cut off the top shows first");
        assert_eq!(fill(cut, -45.0), top(6));
        assert_eq!(fill(cut, 30.0), None, "what is cut off the bottom shows first");
        let short = camera("overdrawlow = 20\n");
        let short_crop = short.crop(one_to_one(), 200, 240);
        assert_eq!(short_crop, crop(-20.0, -20.0), "centred, 20 below itself");
        assert_eq!(
            short.overdraw_fill(one_to_one(), short_crop, 0.0),
            top(20),
            "no overdrawhigh: black above it"
        );
    }

    #[test]
    fn a_shorter_stage_is_centred_within_its_overdraw() {
        let cuts = camera("overdrawlow = 120\n");
        assert_eq!(cuts.crop(one_to_one(), 720, 960), crop(-120.0, -120.0));
        let short = camera("overdrawlow = 20\n");
        assert_eq!(short.crop(one_to_one(), 720, 960), crop(-220.0, -20.0));
    }
}
