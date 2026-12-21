//! What a fight's ticks ask of the host, the sounds, stops, pans and rumbles, and
//! [`CarriedOutRequests`], the memory that hands each over once, however many times its tick
//! runs, and gives the sounds that follow their players a new pan as they move.

use mugen_fight::{FightRumble, FightSound, FightSoundPan, FightSoundStop, FightState, StoppedSounds};

use crate::followed_sounds::FollowedSounds;

/// How many ticks back a sound, a stop, a pan or a rumble is remembered: further than a rollback
/// goes back. An online session corrects at most its prediction window back, which its own
/// bound keeps under this.
pub const TICKS_A_REQUEST_IS_REMEMBERED: u32 = 32;

/// A sound to play or a pan to give what plays, as [`CarriedOutRequests`] hands them over.
pub enum SoundRequest<'a> {
    Play(&'a FightSound),
    Pan(&'a FightSoundPan),
}

/// Where what a fight's tick asks of the host goes, each request once.
pub trait FightRequests {
    /// The tick started a round, which stops every sound still playing.
    fn stop_every_sound(&mut self);

    fn stop_sound(&mut self, stop: &FightSoundStop);

    fn sound(&mut self, request: SoundRequest);

    fn rumble(&mut self, rumble: &FightRumble);
}

/// A sound, a stop, a pan or a rumble a tick asked for.
pub(crate) trait TickRequest: Copy + PartialEq {
    /// What tells it from another request of its tick, which a run of the tick again asks for
    /// alike: all of it but where among the tick's requests it came, which another player's new
    /// request can move.
    fn identity(&self) -> Self {
        *self
    }
}

impl TickRequest for FightSound {
    /// Nor where it sounds from: a run of the tick again after a late input may have moved who
    /// asked, and the sound already playing is the same sound. It goes on from where it is, and
    /// one that follows its player follows it from there.
    fn identity(&self) -> Self {
        Self {
            order: 0,
            screen_x: 0,
            source: mugen_fight::SoundSource::Screen,
            ..*self
        }
    }
}

impl TickRequest for FightSoundStop {}

impl TickRequest for FightSoundPan {
    /// A pan to another place is another pan, and it moves what plays to where the tick run
    /// again says.
    fn identity(&self) -> Self {
        Self { order: 0, ..*self }
    }
}

impl TickRequest for FightRumble {}

/// A request carried out, and the fight's tick after the run of its tick that handed it over.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Remembered<Request> {
    request: Request,
    handed_on: u32,
}

/// What has been carried out of the sounds, the stops, the pans or the rumbles ticks asked for,
/// which stays out of a save. A tick that runs again after a late input asks for the same, and
/// that isn't carried out twice. What the new run didn't ask for has already been heard and
/// stays that way, and what it asks for anew is carried out.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct CarriedOut<Request> {
    recent: Vec<Remembered<Request>>,
}

impl<Request> Default for CarriedOut<Request> {
    fn default() -> Self {
        Self { recent: Vec::new() }
    }
}

impl<Request: TickRequest> CarriedOut<Request> {
    /// Hands over what of `requests`, asked by the run of a tick that left the fight at `tick`,
    /// hasn't been carried out. Two identical requests on one tick are two, so what counts is
    /// how many were carried out.
    pub(crate) fn carry_out_new(&mut self, requests: &[Request], tick: u32, carry_out: impl FnMut(&Request)) {
        self.carry_out_new_where(requests, tick, |_| true, carry_out);
    }

    /// Like [`carry_out_new`](Self::carry_out_new), for the requests `chosen` picks only. Two
    /// identical requests are both picked or both not, so each pick counts its own.
    fn carry_out_new_where(
        &mut self,
        requests: &[Request],
        tick: u32,
        chosen: impl Fn(&Request) -> bool,
        mut carry_out: impl FnMut(&Request),
    ) {
        self.recent
            .retain(|remembered| remembered.handed_on.saturating_add(TICKS_A_REQUEST_IS_REMEMBERED) >= tick);
        for (index, request) in requests.iter().enumerate() {
            if !chosen(request) {
                continue;
            }
            let identity = request.identity();
            let same_before = requests[..index]
                .iter()
                .filter(|other| other.identity() == identity)
                .count();
            let already_done = self
                .recent
                .iter()
                .filter(|other| other.request.identity() == identity)
                .count();
            if already_done <= same_before {
                self.recent.push(Remembered {
                    request: *request,
                    handed_on: tick,
                });
                carry_out(request);
            }
        }
    }

    /// Forgets what `forgotten` picks, so that a run of its tick again hands it over anew.
    fn forget(&mut self, forgotten: impl Fn(&Remembered<Request>) -> bool) {
        self.recent.retain(|remembered| !forgotten(remembered));
    }
}

/// Whether `stop` silences what `pan` pans.
fn stop_reaches(stop: &FightSoundStop, pan: &FightSoundPan) -> bool {
    match stop.stopped {
        StoppedSounds::All => true,
        StoppedSounds::Channel(channel) => pan.reaches(channel),
    }
}

/// What has been carried out of every kind of request a fight's ticks made, so that a tick run
/// again, by a rollback, hands over only what it asks for anew.
///
/// A stop is the one request whose taking effect late changes what came after it. When a tick
/// run again asks for a stop its first run didn't, the host carries it out now, cutting what
/// started on later ticks that it wouldn't have cut on time: those sounds and their pans are
/// forgotten, and the later ticks, as they run again, hand them over anew, so the host starts
/// them again. When a tick run again no longer asks for a stop its first run did, the looping
/// sounds that stop cut, which go on in the corrected fight, are handed over again; a sound that
/// doesn't loop may have ended on its own by then, so it stays cut. Neither happens offline,
/// where no tick runs twice.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct CarriedOutRequests {
    played_sounds: CarriedOut<FightSound>,
    stopped_sounds: CarriedOut<FightSoundStop>,
    panned_sounds: CarriedOut<FightSoundPan>,
    rumbles: CarriedOut<FightRumble>,
    /// The fight's tick after the run that last stopped every sound as it started a round: run
    /// again, it doesn't stop what has started since.
    stopped_every_sound_on: Option<u32>,
    /// The fight's latest tick a run handed requests over at: a run that leaves the fight at it
    /// or before is a tick run again.
    newest_tick: Option<u32>,
    /// The sounds handed over that follow their players.
    followed: FollowedSounds,
}

impl CarriedOutRequests {
    /// Hands over what the last tick of `fight` asked for and hasn't been carried out: a round's
    /// start stopping every sound, then its stops, its sounds and pans, then its rumbles. Then
    /// each sound playing on a channel that follows its player is given a new pan when the
    /// player has moved on screen (`SndPan`'s request), as the fight places a sound. Follows
    /// Ikemen-GO, whose sounds are panned again on every tick.
    pub fn hand_over_new(&mut self, fight: &FightState, requests: &mut (impl FightRequests + ?Sized)) {
        // Moved out while the requests go through it, and back, room and all.
        let mut followed = std::mem::replace(&mut self.followed, FollowedSounds::MOVED_OUT);
        self.hand_over_requests(
            fight,
            &mut Following {
                followed: &mut followed,
                requests: &mut *requests,
            },
        );
        followed.follow(fight, |pan| requests.sound(SoundRequest::Pan(pan)));
        self.followed = followed;
    }

    /// [`hand_over_new`](Self::hand_over_new) but for following the sounds that follow their
    /// players.
    fn hand_over_requests(&mut self, fight: &FightState, requests: &mut (impl FightRequests + ?Sized)) {
        let tick = fight.tick;
        let run_again = self.newest_tick.is_some_and(|newest| tick <= newest);
        self.newest_tick = Some(self.newest_tick.map_or(tick, |newest| newest.max(tick)));
        if run_again {
            self.take_back_stops_no_longer_asked(fight, requests);
        }
        if fight.stops_sounds && self.stopped_every_sound_on != Some(tick) {
            self.stopped_every_sound_on = Some(tick);
            requests.stop_every_sound();
            if run_again {
                self.forget_what_comes_after(&EVERY_SOUND, tick);
            }
        }
        let (stopped_sounds, played_sounds, panned_sounds) = (
            &mut self.stopped_sounds,
            &mut self.played_sounds,
            &mut self.panned_sounds,
        );
        stopped_sounds.carry_out_new(&fight.sound_stops, tick, |stop| {
            requests.stop_sound(stop);
            if run_again {
                forget_after(played_sounds, panned_sounds, stop, tick);
            }
        });
        self.take_new_sounds_and_pans(fight, |request| requests.sound(request));
        self.take_new_rumbles(fight, |rumble| requests.rumble(rumble));
    }

    /// Hands over the stops of the last tick that haven't been carried out, which come before
    /// its sounds.
    pub fn take_new_sound_stops(&mut self, fight: &FightState, stop: impl FnMut(&FightSoundStop)) {
        self.stopped_sounds.carry_out_new(&fight.sound_stops, fight.tick, stop);
    }

    /// Hands over the sounds and pans (`SndPan`) of the last tick that haven't been carried
    /// out, in the order players asked for them: a pan reaches what plays on its channel once
    /// the sounds asked before it have started, and before those asked after it. A tick without
    /// pans, as nearly all are, hands its sounds over in one go.
    pub fn take_new_sounds_and_pans(&mut self, fight: &FightState, mut carry_out: impl FnMut(SoundRequest)) {
        let tick = fight.tick;
        let (sounds, pans) = (&fight.sounds, &fight.sound_pans);
        let mut after = None;
        for pan in pans {
            let before = pan.order;
            self.played_sounds.carry_out_new_where(
                sounds,
                tick,
                |sound| after.is_none_or(|after| sound.order > after) && sound.order < before,
                |sound| carry_out(SoundRequest::Play(sound)),
            );
            self.panned_sounds.carry_out_new_where(
                pans,
                tick,
                |other| other.order == before,
                |pan| carry_out(SoundRequest::Pan(pan)),
            );
            after = Some(before);
        }
        self.played_sounds.carry_out_new_where(
            sounds,
            tick,
            |sound| after.is_none_or(|after| sound.order > after),
            |sound| carry_out(SoundRequest::Play(sound)),
        );
    }

    /// Hands over the rumbles of the last tick that haven't been carried out.
    pub fn take_new_rumbles(&mut self, fight: &FightState, rumble: impl FnMut(&FightRumble)) {
        self.rumbles.carry_out_new(&fight.rumbles, fight.tick, rumble);
    }

    /// Forgets the sounds and pans `stop`, carried out late by the run that left the fight at
    /// `tick`, cut though they came after it.
    fn forget_what_comes_after(&mut self, stop: &FightSoundStop, tick: u32) {
        forget_after(&mut self.played_sounds, &mut self.panned_sounds, stop, tick);
    }

    /// The stops the first run of this tick carried out that this run doesn't ask for: each is
    /// forgotten, and the looping sounds it cut are handed over again.
    fn take_back_stops_no_longer_asked(&mut self, fight: &FightState, requests: &mut (impl FightRequests + ?Sized)) {
        let tick = fight.tick;
        if self.stopped_every_sound_on == Some(tick) && !fight.stops_sounds {
            self.stopped_every_sound_on = None;
            self.hand_over_again_what_was_cut(&EVERY_SOUND, tick, requests);
        }
        let mut index = 0;
        while index < self.stopped_sounds.recent.len() {
            let remembered = self.stopped_sounds.recent[index];
            if remembered.handed_on == tick && !fight.sound_stops.contains(&remembered.request) {
                self.stopped_sounds.recent.swap_remove(index);
                self.hand_over_again_what_was_cut(&remembered.request, tick, requests);
            } else {
                index += 1;
            }
        }
    }

    /// Hands over again each looping sound `stop`, which the run that left the fight at `tick`
    /// no longer asks for, cut: one handed over before that run, the last on its channel, and
    /// that no other stop carried out since cut.
    fn hand_over_again_what_was_cut(
        &self,
        stop: &FightSoundStop,
        tick: u32,
        requests: &mut (impl FightRequests + ?Sized),
    ) {
        let played = &self.played_sounds.recent;
        for (index, remembered) in played.iter().enumerate() {
            let sound = &remembered.request;
            if remembered.handed_on >= tick || !sound.looping || !stop.silences(sound) {
                continue;
            }
            let replaced = sound.channel.is_some_and(|channel| {
                played[index + 1..]
                    .iter()
                    .any(|later| later.handed_on < tick && later.request.channel == Some(channel))
            });
            let cut_since = self.stopped_sounds.recent.iter().any(|other| {
                other.handed_on > remembered.handed_on && other.handed_on <= tick && other.request.silences(sound)
            });
            let stopped_every_sound_since = self
                .stopped_every_sound_on
                .is_some_and(|stopped| stopped > remembered.handed_on && stopped <= tick);
            if !replaced && !cut_since && !stopped_every_sound_since {
                requests.sound(SoundRequest::Play(sound));
            }
        }
    }
}

/// The requests on their way to the host, with what [`FollowedSounds`] needs to know noted as
/// they pass: the sounds that start, the pans that move them and the stops that end them.
struct Following<'a, Requests: FightRequests + ?Sized> {
    followed: &'a mut FollowedSounds,
    requests: &'a mut Requests,
}

impl<Requests: FightRequests + ?Sized> FightRequests for Following<'_, Requests> {
    fn stop_every_sound(&mut self) {
        self.followed.stopped_every_sound();
        self.requests.stop_every_sound();
    }

    fn stop_sound(&mut self, stop: &FightSoundStop) {
        self.followed.stopped(stop);
        self.requests.stop_sound(stop);
    }

    fn sound(&mut self, request: SoundRequest) {
        match request {
            SoundRequest::Play(sound) => self.followed.started(sound),
            SoundRequest::Pan(pan) => self.followed.panned(pan),
        }
        self.requests.sound(request);
    }

    fn rumble(&mut self, rumble: &FightRumble) {
        self.requests.rumble(rumble);
    }
}

/// A stop of every sound, as a round's start asks; its tick is never read.
const EVERY_SOUND: FightSoundStop = FightSoundStop {
    tick: 0,
    stopped: StoppedSounds::All,
};

/// Forgets the sounds and pans handed over after the run that left the fight at `tick` that
/// `stop` reaches.
fn forget_after(
    played_sounds: &mut CarriedOut<FightSound>,
    panned_sounds: &mut CarriedOut<FightSoundPan>,
    stop: &FightSoundStop,
    tick: u32,
) {
    played_sounds.forget(|remembered| remembered.handed_on > tick && stop.silences(&remembered.request));
    panned_sounds.forget(|remembered| remembered.handed_on > tick && stop_reaches(stop, &remembered.request));
}

#[cfg(test)]
mod tests {
    use mugen_animations::AnimationFile;
    use mugen_characters::{CharacterData, CharacterSize};
    use mugen_fight::{FightData, FightScreenDefinition, FightSoundChannel, FightSoundFile, PlayerInSlot, SoundSource};
    use mugen_geometry::Size;
    use mugen_random::Random;
    use mugen_sounds::SoundId;
    use mugen_stages::StageDefinition;
    use mugen_text::TextFile;

    use super::*;

    /// The round time the fight is made with; nothing here runs a tick.
    const ROUND_TIME: i32 = 99;
    /// The tick a stop is asked on, and the one after.
    const STOP_TICK: u32 = 10;
    const LOOP_TICK: u32 = STOP_TICK + 1;
    /// The channel the loop plays on, of the first player.
    const CHANNEL: u8 = 1;
    /// The players whose channels the requests name, by slot: who they are matters only as
    /// that.
    const FIRST: PlayerInSlot = PlayerInSlot { slot: 0, id: 0 };
    const SECOND: PlayerInSlot = PlayerInSlot { slot: 1, id: 1 };

    /// The channel `number` of the first player.
    fn on(number: u8) -> FightSoundChannel {
        FightSoundChannel { player: FIRST, number }
    }

    /// What the host was handed, in order.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Handed {
        StopEverySound,
        Stop(FightSoundStop),
        Play(FightSound),
        Pan(FightSoundPan),
    }

    #[derive(Default)]
    struct Host {
        handed: Vec<Handed>,
    }

    impl FightRequests for Host {
        fn stop_every_sound(&mut self) {
            self.handed.push(Handed::StopEverySound);
        }

        fn stop_sound(&mut self, stop: &FightSoundStop) {
            self.handed.push(Handed::Stop(*stop));
        }

        fn sound(&mut self, request: SoundRequest) {
            self.handed.push(match request {
                SoundRequest::Play(sound) => Handed::Play(*sound),
                SoundRequest::Pan(pan) => Handed::Pan(*pan),
            });
        }

        fn rumble(&mut self, _: &FightRumble) {}
    }

    /// A fight between two standing characters, whose requests the tests write by hand.
    fn fight() -> FightState {
        let stage = StageDefinition::from_text("a.def", &TextFile::default(), mugen_text::NO_LANGUAGE);
        let fight_screen = FightScreenDefinition::from_text("fight.def", &TextFile::default());
        let character = CharacterData::standing(
            Size::new(320, 240),
            CharacterSize::default(),
            AnimationFile::from_text(&TextFile::parse("[Begin Action 0]\n0,0, 0,0, 1\n")),
            320,
        )
        .unwrap();
        let data = FightData::versus(&stage, &fight_screen, [&character, &character], Size::new(320, 240));
        FightState::new(data, Random::new(1), ROUND_TIME)
    }

    fn sound(tick: u32, channel: Option<u8>, looping: bool) -> FightSound {
        FightSound {
            tick,
            file: FightSoundFile::Common,
            sound: SoundId::new(1, 0),
            channel: channel.map(on),
            low_priority: false,
            volume: 1.0,
            frequency_multiplier: 1.0,
            looping,
            screen_x: 0,
            source: SoundSource::Screen,
            order: 0,
        }
    }

    fn channel_stop(tick: u32) -> FightSoundStop {
        FightSoundStop {
            tick,
            stopped: StoppedSounds::Channel(on(CHANNEL)),
        }
    }

    /// Hands over what the run of `tick` asked for, as the fight left after it.
    fn run(
        carried_out: &mut CarriedOutRequests,
        fight: &mut FightState,
        tick: u32,
        stops: &[FightSoundStop],
        sounds: &[FightSound],
        host: &mut Host,
    ) {
        // The fight is left one tick on from the one its requests say asked.
        fight.tick = tick + 1;
        fight.sound_stops = stops.to_vec();
        fight.sounds = sounds.to_vec();
        carried_out.hand_over_new(fight, host);
    }

    #[test]
    fn a_stop_a_correction_adds_hands_over_again_the_loop_that_started_after_it() {
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let one_shot = sound(STOP_TICK, None, false);
        let looped = sound(LOOP_TICK, Some(CHANNEL), true);
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[one_shot], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[looped], &mut host);
        assert_eq!(host.handed, [Handed::Play(one_shot), Handed::Play(looped)]);

        // Corrected, the first tick stops the loop's channel, and the loop starts after it all
        // the same: the late stop cut it, so it starts again. The one-shot of the stop's own tick
        // isn't cut by it and isn't heard twice.
        host.handed.clear();
        let stop = channel_stop(STOP_TICK);
        run(&mut carried_out, &mut fight, STOP_TICK, &[stop], &[one_shot], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[looped], &mut host);
        assert_eq!(host.handed, [Handed::Stop(stop), Handed::Play(looped)]);

        // Run once more alike, nothing is new.
        host.handed.clear();
        run(&mut carried_out, &mut fight, STOP_TICK, &[stop], &[one_shot], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[looped], &mut host);
        assert!(host.handed.is_empty());
    }

    #[test]
    fn a_round_start_a_correction_adds_hands_over_again_what_came_after_it() {
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let looped = sound(LOOP_TICK, Some(CHANNEL), true);
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[looped], &mut host);
        host.handed.clear();
        fight.stops_sounds = true;
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[], &mut host);
        fight.stops_sounds = false;
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[looped], &mut host);
        assert_eq!(host.handed, [Handed::StopEverySound, Handed::Play(looped)]);
    }

    #[test]
    fn played_straight_a_stop_hands_nothing_over_again() {
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let looped = sound(STOP_TICK, Some(CHANNEL), true);
        let stop = channel_stop(LOOP_TICK);
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[looped], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK, &[stop], &[], &mut host);
        run(&mut carried_out, &mut fight, LOOP_TICK + 1, &[], &[], &mut host);
        assert_eq!(host.handed, [Handed::Play(looped), Handed::Stop(stop)]);
    }

    #[test]
    fn a_stop_a_correction_takes_back_hands_over_again_the_loop_it_cut() {
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let looped = sound(STOP_TICK, Some(CHANNEL), true);
        let on_the_seconds = FightSoundChannel {
            player: SECOND,
            number: CHANNEL,
        };
        let one_shot = FightSound {
            channel: Some(on_the_seconds),
            ..sound(STOP_TICK, Some(CHANNEL), false)
        };
        let stop = channel_stop(LOOP_TICK);
        let other_stop = FightSoundStop {
            stopped: StoppedSounds::Channel(on_the_seconds),
            ..stop
        };
        run(
            &mut carried_out,
            &mut fight,
            STOP_TICK,
            &[],
            &[looped, one_shot],
            &mut host,
        );
        run(
            &mut carried_out,
            &mut fight,
            LOOP_TICK,
            &[stop, other_stop],
            &[],
            &mut host,
        );
        host.handed.clear();

        // Corrected, neither stop comes: the loop goes on, so it is handed over again; the
        // one-shot may have ended by itself, so it stays as it is.
        run(
            &mut carried_out,
            &mut fight,
            STOP_TICK,
            &[],
            &[looped, one_shot],
            &mut host,
        );
        run(&mut carried_out, &mut fight, LOOP_TICK, &[], &[], &mut host);
        assert_eq!(host.handed, [Handed::Play(looped)]);

        // Corrected back, the stop is carried out again.
        host.handed.clear();
        run(&mut carried_out, &mut fight, LOOP_TICK, &[stop], &[], &mut host);
        assert_eq!(host.handed, [Handed::Stop(stop)]);
    }

    /// The pans handed over, as the channel each moves and where it puts the sound.
    fn pans(host: &Host) -> Vec<(Option<u8>, i32)> {
        host.handed
            .iter()
            .filter_map(|handed| match handed {
                Handed::Pan(pan) => Some((pan.channel, pan.screen_x)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_sound_from_a_player_follows_it_and_one_from_the_screen_keeps_its_pan() {
        const STEP: f64 = 10.0;
        const FIXED_CHANNEL: u8 = CHANNEL + 1;
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let player = PlayerInSlot {
            slot: 0,
            id: fight.players[0].id(),
        };
        let start = fight.sound_source_x(player).expect("the first player is in the fight");
        let started_at = fight.followed_sound_x(start, 0.0);
        assert!(started_at < 0, "the first player starts on the left: {started_at}");
        let followed = FightSound {
            screen_x: started_at,
            source: SoundSource::Player { player, offset: 0.0 },
            ..sound(STOP_TICK, Some(CHANNEL), true)
        };
        let fixed = FightSound {
            screen_x: started_at,
            ..sound(STOP_TICK, Some(FIXED_CHANNEL), true)
        };
        run(
            &mut carried_out,
            &mut fight,
            STOP_TICK,
            &[],
            &[followed, fixed],
            &mut host,
        );
        assert_eq!(
            host.handed,
            [Handed::Play(followed), Handed::Play(fixed)],
            "no pan where nothing moved"
        );

        // The player walks right: the sound that follows it pans right with it, a tick at a time.
        for step in 1..=3 {
            fight.players[0].position.x += STEP;
            run(&mut carried_out, &mut fight, STOP_TICK + step, &[], &[], &mut host);
        }
        let step = STEP as i32;
        assert_eq!(
            pans(&host),
            [
                (Some(CHANNEL), started_at + step),
                (Some(CHANNEL), started_at + 2 * step),
                (Some(CHANNEL), started_at + 3 * step)
            ],
            "the screen's sound keeps its pan"
        );

        // A tick where nobody moves pans nothing; once its channel is stopped, the sound isn't
        // followed.
        host.handed.clear();
        run(&mut carried_out, &mut fight, STOP_TICK + 4, &[], &[], &mut host);
        assert!(host.handed.is_empty());
        fight.players[0].position.x += STEP;
        run(
            &mut carried_out,
            &mut fight,
            STOP_TICK + 5,
            &[channel_stop(STOP_TICK + 5)],
            &[],
            &mut host,
        );
        assert!(pans(&host).is_empty(), "{:?}", host.handed);
    }

    #[test]
    fn a_snd_pan_from_the_player_follows_it_and_an_abspan_stops_following() {
        const STEP: f64 = 10.0;
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let player = PlayerInSlot {
            slot: 0,
            id: fight.players[0].id(),
        };
        let looped = sound(STOP_TICK, Some(CHANNEL), true);
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[looped], &mut host);
        // SndPan with a pan: from the player, 20 to its right.
        let start = fight.sound_source_x(player).unwrap();
        let from_player = FightSoundPan {
            tick: LOOP_TICK,
            player: FIRST,
            channel: Some(CHANNEL),
            screen_x: fight.followed_sound_x(start, 20.0),
            source: SoundSource::Player { player, offset: 20.0 },
            order: 0,
        };
        fight.tick = LOOP_TICK + 1;
        fight.sounds.clear();
        fight.sound_pans = vec![from_player];
        carried_out.hand_over_new(&fight, &mut host);
        fight.sound_pans.clear();
        fight.players[0].position.x += STEP;
        run(&mut carried_out, &mut fight, LOOP_TICK + 1, &[], &[], &mut host);
        assert_eq!(
            pans(&host),
            [
                (Some(CHANNEL), from_player.screen_x),
                (Some(CHANNEL), from_player.screen_x + STEP as i32)
            ]
        );
        // SndPan with an abspan: it stays there.
        host.handed.clear();
        let absolute = FightSoundPan {
            tick: LOOP_TICK + 2,
            screen_x: 0,
            source: SoundSource::Screen,
            ..from_player
        };
        fight.tick = LOOP_TICK + 3;
        fight.sound_pans = vec![absolute];
        carried_out.hand_over_new(&fight, &mut host);
        fight.sound_pans.clear();
        fight.players[0].position.x += STEP;
        run(&mut carried_out, &mut fight, LOOP_TICK + 3, &[], &[], &mut host);
        assert_eq!(pans(&host), [(Some(CHANNEL), 0)]);
    }

    #[test]
    fn a_sound_run_again_from_another_place_is_heard_once() {
        let (mut carried_out, mut fight, mut host) = (CarriedOutRequests::default(), fight(), Host::default());
        let here = sound(STOP_TICK, None, false);
        let there = FightSound { screen_x: 50, ..here };
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[here], &mut host);
        run(&mut carried_out, &mut fight, STOP_TICK, &[], &[there], &mut host);
        assert_eq!(host.handed, [Handed::Play(here)]);
    }
}
