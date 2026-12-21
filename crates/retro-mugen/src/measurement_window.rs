//! A fixed measurement window in the first fight, for comparing builds on a
//! device: built only with the `measurement-window` feature.
//!
//! The window opens after [`WARM_UP_TICKS`] of the first fight that isn't a
//! demo and closes [`SAMPLED_TICKS`] later, the capture that the engine's
//! frame pacing work asks of each build. At each end the program
//! logs one line with the device's `CLOCK_MONOTONIC` time, which the system
//! compositor stamps presentation times with, and the process's CPU time
//! from `/proc/self/stat`, so a collector can cut its presentation and CPU
//! readings to the same ticks in every build. Nothing else happens per frame
//! but counting ticks.
//!
//! With the `frame-stages` feature as well, the window also starts and stops
//! the engine's frame-stage recording (`HostEffect::SampleFrameStages`). A
//! build without it is the control: the same window and lines, and no
//! recording.

use engine::prelude::*;
use retro_mugen_game::ShownScreen;

/// Ticks of the fight before the window opens, so loading and the first
/// uploads are over.
const WARM_UP_TICKS: u32 = 600;

/// Ticks the window lasts: 30 seconds at 60 ticks a second.
const SAMPLED_TICKS: u32 = 1800;

/// Where the window is.
#[derive(Default)]
pub(crate) struct MeasurementWindow {
    fight_ticks: u32,
    opened: bool,
    closed: bool,
}

impl MeasurementWindow {
    /// Counts the ticks the frame ran while a fight shows, and opens or
    /// closes the window when its ticks are reached.
    #[cfg_attr(not(feature = "frame-stages"), allow(unused_variables))]
    pub(crate) fn update(&mut self, context: &mut FrameContext<'_>, shown: &ShownScreen<'_>, ticks: u32) {
        if self.closed {
            return;
        }
        let ShownScreen::Fight { state, .. } = shown else {
            // A fight left before the window closed ends it there, so a recording stops and is
            // written, said to be cut short.
            if self.opened {
                self.close(context, "closes early");
            }
            return;
        };
        if state.demo.is_some() {
            return;
        }
        self.fight_ticks += ticks;
        if !self.opened && self.fight_ticks >= WARM_UP_TICKS {
            self.opened = true;
            log_edge("opens", self.fight_ticks);
            #[cfg(feature = "frame-stages")]
            context
                .host_effects
                .push(engine::HostEffect::SampleFrameStages(engine::FrameStageSampling::Start));
        } else if self.opened && self.fight_ticks >= WARM_UP_TICKS + SAMPLED_TICKS {
            self.close(context, "closes");
        }
    }

    #[cfg_attr(not(feature = "frame-stages"), allow(unused_variables))]
    fn close(&mut self, context: &mut FrameContext<'_>, edge: &str) {
        self.closed = true;
        log_edge(edge, self.fight_ticks);
        #[cfg(feature = "frame-stages")]
        context
            .host_effects
            .push(engine::HostEffect::SampleFrameStages(engine::FrameStageSampling::Stop));
    }
}

fn log_edge(edge: &str, fight_ticks: u32) {
    let monotonic = monotonic_ns().map_or("unknown".to_owned(), |value| value.to_string());
    let cpu = process_cpu_ticks().map_or("unknown".to_owned(), |(user, system)| format!("{user},{system}"));
    engine::log::info!(
        "measurement window {edge}: fight_tick={fight_ticks} monotonic_ns={monotonic} \
         process_cpu_clock_ticks_user_system={cpu}"
    );
}

/// `CLOCK_MONOTONIC` now, where the host has it.
fn monotonic_ns() -> Option<u64> {
    #[cfg(unix)]
    {
        const NANOS_PER_SECOND: u64 = 1_000_000_000;
        let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `time` is a valid, writable timespec.
        let result = unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time) };
        (result == 0).then(|| time.tv_sec as u64 * NANOS_PER_SECOND + time.tv_nsec as u64)
    }
    #[cfg(not(unix))]
    None
}

/// The process's user and system CPU time, in the kernel's clock ticks, from
/// `/proc/self/stat` (Linux and Android).
fn process_cpu_ticks() -> Option<(u64, u64)> {
    // The process name, in parentheses, may hold spaces; the fields after it
    // are plain. `utime` and `stime` are the 14th and 15th fields, so the
    // 12th and 13th after the name's closing parenthesis.
    const USER_FIELD_AFTER_NAME: usize = 11;
    let text = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after_name = &text[text.rfind(')')? + 1..];
    let mut fields = after_name.split_whitespace().skip(USER_FIELD_AFTER_NAME);
    let user = fields.next()?.parse().ok()?;
    let system = fields.next()?.parse().ok()?;
    Some((user, system))
}
