use mugen_sprites::Blending;

use super::engine_values::engine_weight;
use super::*;
use engine::prelude::*;

#[test]
fn blend_weights_out_of_256_stay_exact() {
    let weight = |value: u16| engine_weight(value).get();
    assert_eq!(weight(0), 0.0);
    assert_eq!(weight(256), 1.0);
    // 255/256 is just under full strength, not full strength.
    assert_eq!(weight(255), 255.0 / 256.0);
    // Not the nearest 255th (207/255), which rounds some colours apart.
    assert_eq!(weight(208), 0.8125);
    assert_eq!(weight(48), 0.1875);
    // M.U.G.E.N allows more than full strength; the engine can't.
    assert_eq!(weight(512), 1.0);
}

#[test]
fn blendings_become_engine_blend_modes() {
    assert_eq!(blend_mode(Blending::None), BlendMode::Alpha);
    assert_eq!(blend_mode(Blending::Subtract), BlendMode::Subtract);
    assert_eq!(blend_mode(Blending::ADD), BlendMode::Add);
    assert_eq!(
        blend_mode(Blending::ADD_HALF_DESTINATION),
        BlendMode::alpha_src_dst(1.0, 0.5).unwrap()
    );
    assert_eq!(
        blend_mode(Blending::Add {
            source_weight: 208,
            destination_weight: 48
        }),
        BlendMode::alpha_src_dst(0.8125, 0.1875).unwrap()
    );
}

fn renderer() -> engine::Renderer {
    engine::host::RuntimeBuilder::new()
        .unwrap()
        .take_renderer(engine::RendererConfig::default())
        .unwrap()
}

/// A sprite file of the stock content, when `RETRO_MUGEN_CONTENT` names it.
fn stock_sprite_file() -> Option<std::sync::Arc<mugen_sprites::SpriteFile>> {
    let Some(content) = std::env::var_os("RETRO_MUGEN_CONTENT") else {
        eprintln!("RETRO_MUGEN_CONTENT is not set; skipping");
        return None;
    };
    let bytes = std::fs::read(std::path::Path::new(&content).join("data/kfm/logo.sff")).unwrap();
    Some(std::sync::Arc::new(
        mugen_sprites::SpriteFile::parse(bytes.into()).unwrap(),
    ))
}

#[test]
fn images_warm_up_until_a_render_has_uploaded_them() {
    let Some(file) = stock_sprite_file() else { return };
    let mut renderer = renderer();
    let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
    assert!(!images.warm_up(&mut renderer), "nothing made");
    for id in file.ids() {
        images
            .sprite(&mut renderer, &file, id, MaskPolicy::Index0Transparent)
            .unwrap();
    }
    assert!(images.warm_up(&mut renderer), "not rendered yet");
    let mut primitives = Vec::new();
    renderer.render_primitives_into(&mut primitives);
    renderer.record_render(&engine::RenderStats::default());
    assert!(!images.warm_up(&mut renderer));
}

#[test]
fn the_options_screens_stand_in_font_is_drawn_with_the_bundled_font() {
    let mut renderer = renderer();
    let mut images = ScreenImages::new(&mut renderer, &SharedFonts::default()).unwrap();
    // What a content without `font/options.def` gets, on a screen 720 tall.
    let fonts = retro_mugen_game::OptionsFonts::new(None, None, None, 720);
    let made = images.fonts().font(&mut renderer, &fonts.font).unwrap();
    let ScreenFont::TrueType { font } = made else {
        panic!("the stand-in is a TrueType font");
    };
    let metrics = renderer.font_metrics(*font, 30).unwrap();
    assert!(metrics.is_some_and(|metrics| metrics.ascent > 0.0));
}
