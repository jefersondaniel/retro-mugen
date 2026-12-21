//! [`HostPrompts`]: which of the prompts that tell the player what the device needs shows. They
//! show only in a phone's or a tablet's browser, one at a time.
//!
//! - **The sound.** A browser starts the sound only at a click, tap or key press; until then the
//!   engine's `Audio::is_unlocked` is false, and on every other host it is always true. A
//!   desktop's or a TV's player clicks or presses a key anyway, which starts the sound, where a
//!   phone's may play with a pad and never touch it. The prompt shows while the sound is held.
//!   Should the browser stop the sound again (iOS does for a call), it shows again.
//! - **A controller.** Once the sound plays, a phone or a tablet with no controller is told the
//!   game is played with one, until one connects; it comes back should the controller disconnect.
//!   A player who presses a key has a keyboard, which plays the game too: the prompt then never
//!   shows again in the session. The app on Android never shows it: there the program can't tell
//!   a phone from a TV, whose remote is its controller.
//!
//! Which one shows follows from what the host reads this frame and whether a key has been
//! pressed, so one gives way to the other at once, with no frame between them showing none.

use retro_mugen_engine_host::views::{HostPrompt, SoundGesture};

/// What the program reads of the host each frame, for which prompt it wants.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HostReadings {
    /// Whether the browser has started the sound (the engine's `Audio::is_unlocked`).
    pub(crate) sound_unlocked: bool,
    /// Whether a controller is connected: in a browser, one whose buttons have been pressed.
    pub(crate) controller_connected: bool,
}

pub(crate) struct HostPrompts {
    /// What starts the sound on this host, `None` where no prompt ever shows: anywhere but a
    /// phone's or a tablet's browser.
    gesture: Option<SoundGesture>,
    /// Whether the player has pressed a key this session: one with a keyboard can play.
    keyboard_used: bool,
}

impl HostPrompts {
    pub(crate) fn new() -> Self {
        Self::telling(host_gesture())
    }

    /// Prompts that tell `gesture` for the sound, or never show.
    fn telling(gesture: Option<SoundGesture>) -> Self {
        Self {
            gesture,
            keyboard_used: false,
        }
    }

    /// Whether a key press would still change anything: on a phone or a tablet, until the
    /// player has pressed one. Nothing else needs the keyboard read.
    pub(crate) fn listens_for_keys(&self) -> bool {
        self.gesture.is_some() && !self.keyboard_used
    }

    /// Notes a key pressed this frame, read before anything may make the frame wait: a press is
    /// seen on its first frame only, so a frame that returns early would lose it.
    pub(crate) fn notice_key_press(&mut self, key_pressed: bool) {
        self.keyboard_used |= key_pressed;
    }

    /// The prompt the host's `readings` call for, `None` when it needs none: always on a host
    /// that is not a phone's or a tablet's browser, which isn't read either.
    pub(crate) fn wanted(&self, readings: impl FnOnce() -> HostReadings) -> Option<HostPrompt> {
        let gesture = self.gesture?;
        let readings = readings();
        if !readings.sound_unlocked {
            Some(HostPrompt::Sound(gesture))
        } else if !readings.controller_connected && !self.keyboard_used {
            Some(HostPrompt::ControllerRequired)
        } else {
            None
        }
    }
}

/// User-agent words of Apple's phones and tablets: iOS, and iPadOS, whose Safari says
/// `Macintosh` as a Mac's does, but has touch points. Apple makes no TV with a browser.
#[cfg(any(target_arch = "wasm32", test))]
const APPLE_PHONE_AND_TABLET_WORDS: [&str; 3] = ["iPhone", "iPad", "Macintosh"];

/// Words a TV system puts in its user agent, matched in any case: LG webOS (`Web0S`, `NetCast`),
/// Samsung Tizen's `SMART-TV`, other sets' `SmartTV` and `HbbTV`, Sony's `BRAVIA`, Android TV,
/// Google TV and Chromecast (`CrKey`), Xiaomi's boxes (`MIBOX`), and `AppleTV`; and an Amazon
/// Fire TV, by its model ([`is_fire_tv_model`]), not by its Silk browser, which Fire tablets have
/// too. The engine looks for the same words to make a TV
/// fullscreen; a TV is never told to tap.
#[cfg(any(target_arch = "wasm32", test))]
const TELEVISION_WORDS: [&str; 12] = [
    "smarttv",
    "smart-tv",
    "web0s",
    "netcast",
    "hbbtv",
    "bravia",
    "android tv",
    "googletv",
    "chromecast",
    "crkey",
    "mibox",
    "appletv",
];

/// How an Amazon Fire TV's model name starts (`AFTMM`, `AFTKA`); a Fire tablet's is `KF…`.
#[cfg(any(target_arch = "wasm32", test))]
const FIRE_TV_MODEL_PREFIX: &str = "AFT";

/// Whether a user-agent word is a Fire TV model: `AFT` and at least one more capital or digit.
#[cfg(any(target_arch = "wasm32", test))]
fn is_fire_tv_model(word: &str) -> bool {
    word.strip_prefix(FIRE_TV_MODEL_PREFIX).is_some_and(|model| {
        !model.is_empty()
            && model
                .chars()
                .all(|character| character.is_ascii_uppercase() || character.is_ascii_digit())
    })
}

/// Whether a browser with this `navigator.userAgent`, `navigator.maxTouchPoints` and primary
/// pointer is on a phone or a tablet. A browser whose user agent names a TV system never is,
/// whatever it reports of touch. Otherwise it must have a touchscreen, which TVs and most desktops
/// don't; with one, either its primary pointer is coarse (a finger), or it is Apple's, which has
/// no desktop on a touchscreen, so an iPad with a trackpad attached is still a tablet. A laptop
/// with a touchscreen, whose primary pointer is its trackpad, is a desktop, and so is an Android
/// device whose primary pointer is fine: an Android TV may report a touch input with its remote's
/// pointer, and an Android tablet with a mouse attached is the rarer case.
#[cfg(any(target_arch = "wasm32", test))]
fn is_phone_or_tablet(user_agent: &str, touch_points: i32, coarse_pointer: bool) -> bool {
    let lowered = user_agent.to_ascii_lowercase();
    let names_a_television = TELEVISION_WORDS.iter().any(|word| lowered.contains(word))
        || user_agent
            .split(|character: char| !character.is_ascii_alphanumeric())
            .any(is_fire_tv_model);
    if names_a_television {
        return false;
    }
    touch_points > 0
        && (coarse_pointer
            || APPLE_PHONE_AND_TABLET_WORDS
                .iter()
                .any(|word| user_agent.contains(word)))
}

/// What starts the sound in this browser on a phone or a tablet: a tap, with fullscreen where the
/// page can have it. `None` elsewhere.
#[cfg(target_arch = "wasm32")]
fn host_gesture() -> Option<SoundGesture> {
    /// The media query a finger as the primary pointer matches, and a mouse or a remote doesn't.
    const COARSE_POINTER: &str = "(pointer: coarse)";
    let window = web_sys::window()?;
    let navigator = window.navigator();
    let coarse_pointer = window
        .match_media(COARSE_POINTER)
        .ok()
        .flatten()
        .is_some_and(|query| query.matches());
    let user_agent = navigator.user_agent().unwrap_or_default();
    if !is_phone_or_tablet(&user_agent, navigator.max_touch_points(), coarse_pointer) {
        return None;
    }
    let fullscreen = window.document().is_some_and(|document| document.fullscreen_enabled());
    Some(if fullscreen {
        SoundGesture::TapForFullscreen
    } else {
        SoundGesture::Tap
    })
}

/// Other hosts never hold the sound, so the box never shows.
#[cfg(not(target_arch = "wasm32"))]
fn host_gesture() -> Option<SoundGesture> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sound held, before the first tap, with a controller already there.
    const HELD: HostReadings = HostReadings {
        sound_unlocked: false,
        controller_connected: true,
    };
    /// The sound started, and a controller connected.
    const READY: HostReadings = HostReadings {
        sound_unlocked: true,
        controller_connected: true,
    };
    /// The sound started, and no controller.
    const NO_CONTROLLER: HostReadings = HostReadings {
        sound_unlocked: true,
        controller_connected: false,
    };

    fn prompts() -> HostPrompts {
        HostPrompts::telling(Some(SoundGesture::TapForFullscreen))
    }

    const SOUND: HostPrompt = HostPrompt::Sound(SoundGesture::TapForFullscreen);

    #[test]
    fn the_sound_prompt_shows_while_the_sound_is_held() {
        let prompts = prompts();
        assert_eq!(prompts.wanted(|| HELD), Some(SOUND));
        assert_eq!(prompts.wanted(|| READY), None, "gone once it starts");
        assert_eq!(prompts.wanted(|| HELD), Some(SOUND), "back should the browser stop it");
    }

    #[test]
    fn away_from_a_phone_or_a_tablet_no_prompt_shows_nor_is_anything_read() {
        let prompts = HostPrompts::telling(None);
        assert_eq!(prompts.wanted(|| panic!("the host isn't read")), None);
        assert!(!prompts.listens_for_keys());
    }

    #[test]
    fn without_a_controller_its_prompt_takes_the_sound_prompts_place_at_once() {
        let held_without_one = HostReadings {
            controller_connected: false,
            ..HELD
        };
        let prompts = prompts();
        assert_eq!(prompts.wanted(|| held_without_one), Some(SOUND), "one at a time");
        assert_eq!(
            prompts.wanted(|| NO_CONTROLLER),
            Some(HostPrompt::ControllerRequired),
            "no frame between them shows none"
        );
        assert_eq!(prompts.wanted(|| READY), None, "gone once one connects");
        assert_eq!(
            prompts.wanted(|| NO_CONTROLLER),
            Some(HostPrompt::ControllerRequired),
            "back once it disconnects"
        );
    }

    #[test]
    fn a_player_who_presses_a_key_is_never_asked_for_a_controller_again() {
        let mut prompts = prompts();
        assert!(prompts.listens_for_keys());
        prompts.notice_key_press(false);
        assert_eq!(prompts.wanted(|| NO_CONTROLLER), Some(HostPrompt::ControllerRequired));
        prompts.notice_key_press(true);
        assert!(!prompts.listens_for_keys(), "the keyboard isn't read again");
        assert_eq!(prompts.wanted(|| NO_CONTROLLER), None);
        prompts.notice_key_press(false);
        assert_eq!(prompts.wanted(|| NO_CONTROLLER), None);
        assert_eq!(prompts.wanted(|| HELD), Some(SOUND), "the sound's still shows");
    }

    #[test]
    fn phones_and_tablets_are_told_from_desktops_and_televisions() {
        let android = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 Chrome/155.0 Mobile Safari/537.36";
        let iphone =
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148 Safari/604.1";
        let mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 Version/18.0 Safari/605.1.15";
        let windows = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/155.0 Safari/537.36";
        let webos = "Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 Chrome/94.0 Safari/537.36";
        assert!(is_phone_or_tablet(android, 5, true), "an Android phone");
        assert!(is_phone_or_tablet(iphone, 5, true), "an iPhone");
        assert!(
            is_phone_or_tablet(mac, 5, false),
            "an iPad with a trackpad, which says Macintosh"
        );
        assert!(!is_phone_or_tablet(android, 10, false), "Android with a fine pointer");
        assert!(
            is_phone_or_tablet(windows, 10, true),
            "a Windows tablet without its keyboard"
        );
        assert!(!is_phone_or_tablet(mac, 0, false), "a Mac");
        assert!(!is_phone_or_tablet(windows, 10, false), "a laptop with a touchscreen");
        assert!(!is_phone_or_tablet(windows, 0, false), "a desktop");
        assert!(
            !is_phone_or_tablet(webos, 0, true),
            "a TV whose remote says it is coarse"
        );
        let android_tv =
            "Mozilla/5.0 (Linux; Android 11; SHIELD Android TV) AppleWebKit/537.36 Chrome/120.0 Safari/537.36";
        assert!(!is_phone_or_tablet(android_tv, 0, false), "an Android TV");
        assert!(
            !is_phone_or_tablet(android_tv, 1, false),
            "an Android TV that reports a touch input with a fine pointer"
        );
        // A TV named in its user agent never gets the prompt, even reporting a touch input and a
        // coarse pointer.
        for television in [
            android_tv,
            webos,
            "Mozilla/5.0 (SMART-TV; LINUX; Tizen 6.0) AppleWebKit/537.36 76.0.3809.146/6.0 TV Safari/537.36",
            "Mozilla/5.0 (Linux; Android 9; AFTMM Build/PS7633; wv) AppleWebKit/537.36 Chrome/120.0 Mobile Safari/537.36 Silk/120.3.2",
            "Mozilla/5.0 (Linux; Android 12; Chromecast Build/STTE.230319.008) AppleWebKit/537.36 Chrome/120.0 Safari/537.36",
            "Mozilla/5.0 (Linux; Android 10; BRAVIA 4K VH2 Build/QTG3.200305.006.S292) AppleWebKit/537.36 Chrome/99.0 Mobile Safari/537.36",
            "AppleTV11,1/11.1",
        ] {
            assert!(!is_phone_or_tablet(television, 5, true), "{television}");
        }
        let fire_tablet =
            "Mozilla/5.0 (Linux; Android 11; KFTRWI) AppleWebKit/537.36 Chrome/120.0 Safari/537.36 Silk/120.3.2";
        assert!(
            is_phone_or_tablet(fire_tablet, 5, true),
            "a Fire tablet, whose browser is Silk too"
        );
    }
}
