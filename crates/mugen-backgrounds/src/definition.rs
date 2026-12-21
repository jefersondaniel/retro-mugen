//! [`BackgroundDefinition`]: a whole background, read from its
//! `[<Name>def]` section and its element sections.

use mugen_geometry::{Size, Vec2};
use mugen_sprites::{Color, SpriteId};
use mugen_text::{TextFile, TextSection, ValueSource};

use crate::clear_color::ClearColorParts;
use crate::controller::ControllerDefaults;
use crate::element::FOLLOWS_CAMERA;
use crate::{BackgroundController, BackgroundElement};

/// The clear colour a non-zero `debugbg` asks for: magenta, so gaps in a
/// background stand out.
const DEBUG_CLEAR_COLOR: Color = Color::new(255, 0, 255);

/// A whole background: `[<Name>BGdef]` and its elements, in file order.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct BackgroundDefinition {
    /// The sprite file the elements use, when it is not the screen's own.
    pub sprite_file: Option<String>,
    /// The colour the screen is cleared to before drawing. `None` means the
    /// screen is not cleared, so each frame draws over the one before, as it is when neither
    /// `bgclearcolor` nor `debugbg` is written.
    pub clear_color: Option<Color>,
    pub elements: Vec<BackgroundElement>,
    /// `[<Name>Ctrl]` sections, which change elements while it runs, in file order.
    pub controllers: Vec<BackgroundController>,
}

impl BackgroundDefinition {
    /// Reads the background called `name` (such as `TitleBG`) from `file`:
    /// `[TitleBGdef]`, or `[<language>.TitleBGdef]` when that section exists, and the sections
    /// `[TitleBG]` and `[TitleBG <anything>]`. Elements and controllers are read in file order,
    /// so no language replaces them, as M.U.G.E.N 1.1's localization notes say. `local_size` is
    /// the content's `localcoord`, used to place `maskwindow`s. The elements are read alike
    /// whatever version the file says: a stage's, a motif's and a storyboard's.
    pub fn from_text(file: &TextFile, name: &str, language: &str, local_size: Size) -> Self {
        let definition = file.localized_section_or_empty(&format!("{name}def"), language);
        let mut elements: Vec<BackgroundElement> = Vec::new();
        let mut link: Option<LinkRoot> = None;
        for section in file.sections_named(name) {
            // A section that reads as no element keeps a place of its own, as a blank element
            // that later links are placed from and controllers count past.
            let mut element = BackgroundElement::from_section(section, local_size)
                .unwrap_or_else(|| BackgroundElement::blank(section.name()));
            follow_link(&mut element, section, &mut link);
            elements.push(element);
        }
        let controllers = read_controllers(file, name, &elements);
        Self {
            sprite_file: definition.text("spr").map(str::to_string),
            clear_color: read_clear_color(definition),
            elements,
            controllers,
        }
    }

    /// Every sprite drawn without an animation, for loading them ahead of
    /// time.
    pub fn sprites(&self) -> impl Iterator<Item = SpriteId> + '_ {
        self.elements.iter().filter_map(|element| element.kind.still_sprite())
    }
}

/// `[<Name>CtrlDef]` and `[<Name>Ctrl]` sections in file order, each controller with the defaults
/// of the last definition before it.
fn read_controllers(file: &TextFile, name: &str, elements: &[BackgroundElement]) -> Vec<BackgroundController> {
    let definition_name = format!("{name}CtrlDef");
    let controller_name = format!("{name}Ctrl");
    // A controller before any `[BGCtrlDef]` takes the defaults of none: no element, no loop.
    let mut defaults: Option<ControllerDefaults> = None;
    let mut controllers = Vec::new();
    for section in file.sections() {
        if section.name_after(&definition_name).is_some() {
            defaults = Some(ControllerDefaults::from_section(section));
        } else if section.name_after(&controller_name).is_some() {
            let defaults = defaults.get_or_insert_with(ControllerDefaults::default);
            controllers.extend(BackgroundController::from_section(section, defaults, elements));
        }
    }
    controllers
}

/// What a linked element takes from the last element before it that isn't linked.
#[derive(Clone, Copy)]
struct LinkRoot {
    delta: Vec2,
    velocity: Vec2,
}

/// A linked element moves with the camera as the element it is linked to does, whatever its own
/// `delta` says, and starts with that element's velocity unless it writes its own, a part at a
/// time. A linked element with no unlinked element before it takes nothing: it follows the
/// camera fully, as a missing `delta` does, and keeps its own velocity. Follows Ikemen-GO.
fn follow_link(element: &mut BackgroundElement, section: &TextSection, link: &mut Option<LinkRoot>) {
    if !element.position_link {
        *link = Some(LinkRoot {
            delta: element.delta,
            velocity: element.velocity,
        });
        return;
    }
    match link {
        Some(root) => {
            element.delta = root.delta;
            element.velocity = section.get_or("velocity", root.velocity);
        }
        None => element.delta = FOLLOWS_CAMERA,
    }
}

/// The clear colour from `debugbg` and `bgclearcolor` ([`ClearColorParts`]). A `debugbg` whose
/// whole number isn't 0 clears to magenta whatever `bgclearcolor` says; otherwise `bgclearcolor`
/// decides, and without it nothing is cleared. Follows Ikemen-GO.
fn read_clear_color(definition: &TextSection) -> Option<Color> {
    if definition.integer("debugbg").is_some_and(|debug| debug != 0) {
        return Some(DEBUG_CLEAR_COLOR);
    }
    let mut parts = ClearColorParts::UNWRITTEN;
    if let Some(written) = definition.list("bgclearcolor") {
        parts.read(written);
    }
    parts.color()
}
