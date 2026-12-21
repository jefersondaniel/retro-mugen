//! Two sessions on hosts with clocks of their own, over paths timed in real time: what a match
//! over a long trip costs in stalls, skips and corrections.
//!
//! The checks hold the session to what a steady trip and a path that holds datagrams back may
//! cost. The study prints the same counts for more kinds of host and path, and for other windows
//! and delays; run it with
//! `cargo test -p netplay --release --test paced_hosts -- --ignored --nocapture`.

mod support;

use netplay::{SeatSet, SessionSettings};

use support::paced_host::{run, HostCounts, HostScript, PacedHost, MICROSECONDS_PER_SECOND, TICKS_PER_SECOND};
use support::peers::{assert_matches_baseline, buttons_held_a_while};
use support::timed_path::{PathScript, TimedPath, MICROSECONDS_PER_MILLISECOND};

/// Three minutes, the length of the match measured between two continents.
const MATCH_SECONDS: u64 = 180;
/// The ticks a host's clock brings due in a match.
const MATCH_TICKS: u32 = (MATCH_SECONDS * TICKS_PER_SECOND) as u32;
/// The seeds each scenario is played with: the same before a change and after it.
const SEEDS: [i32; 5] = [1, 2, 3, 4, 5];

#[derive(Clone, Copy)]
struct Scenario {
    label: &'static str,
    hosts: [HostScript; 2],
    paths: [PathScript; 2],
    /// Whether both ways stall at the same times, as when one hop of the path holds everything
    /// that crosses it, or each on its own.
    stall_together: bool,
    settings: SessionSettings,
}

fn play(scenario: &Scenario, seed: i32) -> [PacedHost; 2] {
    /// Seeds of one match are this far apart, so that no two of its draws are the same.
    const SEED_STRIDE: i32 = 100;
    let logged_ticks = (MATCH_TICKS + TICKS_PER_SECOND as u32) as usize;
    let seats = [SeatSet::one(0), SeatSet::one(1)];
    let mut hosts = [0, 1].map(|index| {
        PacedHost::new(
            seed * SEED_STRIDE + index as i32,
            scenario.hosts[index],
            scenario.settings,
            seats[index],
            seats[1 - index],
            buttons_held_a_while,
            logged_ticks,
        )
    });
    let mut paths = [0, 1].map(|index| {
        let own_seed = seed * SEED_STRIDE + 10 + index as i32;
        let stall_seed = if scenario.stall_together {
            seed * SEED_STRIDE + 20
        } else {
            own_seed + 10
        };
        TimedPath::new(own_seed, stall_seed, scenario.paths[index])
    });
    run(&mut hosts, &mut paths, MATCH_SECONDS * MICROSECONDS_PER_SECOND);
    // Whatever the path and the hosts did, both peers ran the fight the buttons give.
    for host in &hosts {
        assert_matches_baseline(&host.peer, [&hosts[0].peer, &hosts[1].peer]);
    }
    hosts
}

/// Each seat's counts over a match, summed over [`SEEDS`].
fn play_every_seed(scenario: &Scenario) -> [HostCounts; 2] {
    let mut totals = [HostCounts::default(), HostCounts::default()];
    for seed in SEEDS {
        let hosts = play(scenario, seed);
        for (total, host) in totals.iter_mut().zip(&hosts) {
            total.add(&host.counts);
        }
    }
    totals
}

fn show(scenario: &Scenario, totals: &[HostCounts; 2]) {
    let matches = SEEDS.len() as f64;
    println!("{}", scenario.label);
    for (index, counts) in totals.iter().enumerate() {
        let each = |count: u32| f64::from(count) / matches;
        println!(
            "  seat {index}, a match: ran {:7.0} | stalled {:5.1}, skipped {:5.1}, dropped {:5.1} \
             | again {:6.1} in {:5.1}, deepest {} | predicted {:.2} avg {} most",
            each(counts.ran),
            each(counts.stalled),
            each(counts.skipped),
            each(counts.dropped_ticks),
            each(counts.replayed_ticks),
            each(counts.corrections),
            counts.deepest_correction,
            counts.mean_predicted(),
            counts.most_predicted(),
        );
    }
}

const fn milliseconds(count: u64) -> u64 {
    count * MICROSECONDS_PER_MILLISECOND
}

/// The trip measured between the two continents by a dozen pings: 134 to 160 ms there and back.
const LONG_PATH: PathScript = PathScript {
    trip_microseconds: milliseconds(67),
    jitter_microseconds: milliseconds(13),
    ..PathScript::steady(0)
};

/// The same trip as it was measured at 60 packets a second: three or four times a second each
/// way the path holds what is sent, for 50 ms on average and now and then for over 150 ms, and
/// lets it go together. A match over it stalled on 2.6% of its ticks and received 3% of its
/// datagrams after a gap of more than three ticks, as a match over the real path did.
const BURSTY_PATH: PathScript = PathScript {
    stall_every_microseconds: milliseconds(230),
    stall_microseconds: milliseconds(50),
    ..LONG_PATH
};

/// The same path at a worse hour, as another match over it found it: it holds what is sent
/// twice as long, 100 ms on average and now and then for a third of a second. That match stalled
/// on 12% of its ticks.
const WORSE_PATH: PathScript = PathScript {
    stall_every_microseconds: milliseconds(230),
    stall_microseconds: milliseconds(100),
    ..LONG_PATH
};

/// Two machines in one town: 10 ms each way, a little jitter.
const SHORT_PATH: PathScript = PathScript {
    trip_microseconds: milliseconds(10),
    jitter_microseconds: milliseconds(3),
    ..PathScript::steady(0)
};

/// Seat 1 begins when the start reaches it, a trip after seat 0.
fn beginning_a_trip_late(host: HostScript, path: PathScript) -> HostScript {
    HostScript {
        begins_at_microseconds: path.trip_microseconds + path.jitter_microseconds / 2,
        ..host
    }
}

fn bots_over(label: &'static str, path: PathScript) -> Scenario {
    Scenario {
        label,
        hosts: [HostScript::BOT, beginning_a_trip_late(HostScript::BOT, path)],
        paths: [path, path],
        stall_together: false,
        settings: SessionSettings::default(),
    }
}

/// A game on a display that is not quite at 60 Hz, as none is, its frames a millisecond uneven.
fn game(parts_per_million: i64) -> HostScript {
    HostScript {
        clock_parts_per_million: parts_per_million,
        wake_jitter_microseconds: milliseconds(1),
        ..HostScript::GAME
    }
}

fn hiccuping(host: HostScript, every_seconds: u64, length_milliseconds: u64) -> HostScript {
    HostScript {
        hiccup_every_microseconds: every_seconds * MICROSECONDS_PER_SECOND,
        hiccup_microseconds: milliseconds(length_milliseconds),
        ..host
    }
}

/// The start's lead is given up within this many ticks: half a second at 60 a second.
const TICKS_THE_START_IS_LEVELLED_IN: u32 = 30;

#[test]
fn a_short_trip_never_predicts_or_stalls_and_skips_only_its_start() {
    let scenario = bots_over("bots, 10 ms each way", SHORT_PATH);
    let [first, second] = play_every_seed(&scenario);
    for counts in [&first, &second] {
        assert_eq!(counts.stalled, 0);
        assert_eq!(counts.replayed_ticks, 0, "the input delay covers the trip");
    }
    // Seat 0 begins a trip ahead, most of a tick here.
    assert!(first.skipped <= SEEDS.len() as u32, "{}", first.skipped);
    assert!(first.latest_skip_at_tick <= TICKS_THE_START_IS_LEVELLED_IN);
    assert_eq!(second.skipped, 0);
}

#[test]
fn a_steady_long_trip_never_stalls_and_only_levels_the_start() {
    /// Seat 0 begins a trip ahead, four ticks or five: it skips that once, and no more.
    const MOST_SKIPS_TO_LEVEL_THE_START: u32 = 5;
    let scenario = bots_over("bots, 67 to 80 ms each way", LONG_PATH);
    let [first, second] = play_every_seed(&scenario);
    assert_eq!(first.stalled + second.stalled, 0);
    assert!(first.skipped <= SEEDS.len() as u32 * MOST_SKIPS_TO_LEVEL_THE_START);
    assert!(
        first.latest_skip_at_tick <= TICKS_THE_START_IS_LEVELLED_IN,
        "at once, not over seconds"
    );
    assert_eq!(second.skipped, 0, "the peer that began late is never ahead");
    // Three ticks run past the confirmed one at 140 ms there and back with a delay of two.
    assert!(second.mean_predicted() < 3.5, "{}", second.mean_predicted());
}

#[test]
fn a_path_that_holds_datagrams_back_costs_stalls_and_few_skips() {
    /// A skip for this many stalls at the most. The time sync that averaged its last eight
    /// measures skipped once for every three stalls over this path, and twelve times a match
    /// with a window so long that nothing stalled: it took the path's holds for leads.
    const STALLS_A_SKIP: u32 = 6;
    for stall_together in [false, true] {
        let scenario = Scenario {
            stall_together,
            ..bots_over("bots, the bursty path", BURSTY_PATH)
        };
        for counts in play_every_seed(&scenario) {
            assert!(counts.stalled > 0, "the path holds datagrams back past the window");
            assert!(
                counts.skipped * STALLS_A_SKIP <= counts.stalled,
                "{} skips for {} stalls",
                counts.skipped,
                counts.stalled
            );
        }
    }
}

#[test]
fn a_window_longer_than_the_paths_holds_neither_stalls_nor_skips() {
    /// Longer than this path holds datagrams back, with the delay.
    const LONG_WINDOW: u32 = 16;
    /// The start's skips, which seat 0 alone makes: its lead of a trip, four ticks or five.
    const MOST_SKIPS_TO_LEVEL_THE_START: u32 = 5;
    let scenario = Scenario {
        settings: SessionSettings {
            prediction_window: LONG_WINDOW,
            ..SessionSettings::default()
        },
        ..bots_over("bots, the bursty path, a long window", BURSTY_PATH)
    };
    let [first, second] = play_every_seed(&scenario);
    let matches = SEEDS.len() as u32;
    assert!(
        first.stalled + second.stalled <= matches,
        "{} and {}",
        first.stalled,
        second.stalled
    );
    assert!(
        first.skipped <= matches * MOST_SKIPS_TO_LEVEL_THE_START,
        "{}",
        first.skipped
    );
    assert!(first.latest_skip_at_tick <= TICKS_THE_START_IS_LEVELLED_IN);
    assert_eq!(second.skipped, 0, "a datagram held back is not a lead");
}

#[test]
fn a_start_held_back_is_levelled_by_one_peer_alone() {
    /// The most a peer leads by when it has run to the end of its window, and so skips.
    const MOST_SKIPS_TO_LEVEL_THE_START: u32 = 10;
    // A path holds what is sent for the fight's first second. Held one way, the peer it leads to
    // waits at the end of its window for a peer it has not heard, and the other, which hears
    // it, runs a window further; when the path lets go, the first takes a second of datagrams
    // at once, of which the oldest say it leads and the newest that it trails.
    let kinds_of_host = [[HostScript::BOT; 2], [game(0); 2]];
    for one_way in [30, 70, 150] {
        let path = mild_path(one_way);
        let held = PathScript {
            held_until_microseconds: MICROSECONDS_PER_SECOND,
            ..path
        };
        for paths in [[path, held], [held, path], [held, held]] {
            for hosts in kinds_of_host {
                let scenario = Scenario {
                    label: "a start held back",
                    hosts,
                    paths,
                    stall_together: false,
                    settings: SessionSettings::default(),
                };
                let which = format!(
                    "{one_way} ms, held {:?}, a wake every {} us",
                    paths.map(|path| path.held_until_microseconds != 0),
                    hosts[0].wake_microseconds
                );
                for seed in SEEDS {
                    let [first, second] = play(&scenario, seed).map(|host| host.counts);
                    if std::env::var_os("SHOW_STARTS").is_some() {
                        println!(
                            "{which}, seed {seed}: skips {} and {}, at the start {} and {}",
                            first.skipped, second.skipped, first.skipped_at_the_start, second.skipped_at_the_start
                        );
                    }
                    assert!(
                        first.skipped_at_the_start == 0 || second.skipped_at_the_start == 0,
                        "{which}, seed {seed}: both peers levelled the start, by {} and {}",
                        first.skipped_at_the_start,
                        second.skipped_at_the_start
                    );
                    let skipped = first.skipped + second.skipped;
                    assert!(
                        skipped <= MOST_SKIPS_TO_LEVEL_THE_START,
                        "{which}, seed {seed}: {skipped}"
                    );
                    // A start measured in whole ticks may be levelled a tick too far, which the
                    // other peer gives up later, in its own time.
                    let later = skipped - first.skipped_at_the_start - second.skipped_at_the_start;
                    assert!(later <= 1, "{which}, seed {seed}: {later} skips after the start");
                }
            }
        }
    }
}

/// A clock a thousandth fast, in parts per million: it gains a tick every 17 seconds.
const A_THOUSANDTH_FAST: i64 = 1_000;

/// A path whose datagrams wait in a queue: a tick of trip and three of queue, at 60 a second.
const QUEUED_PATH: PathScript = PathScript {
    trip_microseconds: milliseconds(17),
    queue_microseconds: milliseconds(50),
    ..PathScript::steady(0)
};

#[test]
fn a_datagram_that_comes_straight_now_and_then_keeps_no_lead() {
    /// One datagram in this many finds no queue, on the way to the peer whose clock is fast.
    const STRAIGHT_EVERY: u32 = 75;
    /// A quarter of a tick: how much further the fast peer may predict, on average, when some
    /// datagrams come straight.
    const MOST_PREDICTED_FURTHER: f64 = 0.25;
    let over = |label: &'static str, way_back: PathScript| Scenario {
        label,
        hosts: [
            HostScript {
                clock_parts_per_million: A_THOUSANDTH_FAST,
                ..HostScript::BOT
            },
            HostScript::BOT,
        ],
        paths: [QUEUED_PATH, way_back],
        stall_together: false,
        settings: SessionSettings::default(),
    };
    let every_one_queued = over("bots, a queue of 50 ms each way, seat 0 a thousandth fast", QUEUED_PATH);
    let some_straight = over(
        "the same, one datagram in 75 to seat 0 finds no queue",
        PathScript {
            straight_every: STRAIGHT_EVERY,
            ..QUEUED_PATH
        },
    );
    let [queued, _] = play_every_seed(&every_one_queued);
    let [straight, _] = play_every_seed(&some_straight);
    // The fast peer gives up each tick it gains, eleven in a match. Taking the least of its
    // measures, it took each datagram that came straight for half a second without a lead, never
    // measured a whole second of one, and ran most of a tick further ahead for the whole match.
    assert!(
        straight.skipped + SEEDS.len() as u32 >= queued.skipped,
        "{} skips, {} with every datagram queued",
        straight.skipped,
        queued.skipped
    );
    assert!(
        straight.mean_predicted() < queued.mean_predicted() + MOST_PREDICTED_FURTHER,
        "{} ticks predicted, {} with every datagram queued",
        straight.mean_predicted(),
        queued.mean_predicted()
    );
}

#[test]
#[ignore = "a study that prints; see the file's notes"]
fn what_a_long_trip_costs() {
    let default_settings = SessionSettings::default();
    let steady = PathScript::steady(70);
    let sending_on_the_same_frame = |host: HostScript| HostScript {
        sends_on_next_wake: false,
        ..host
    };
    let mut scenarios = vec![
        bots_over("bots, 10 ms each way", SHORT_PATH),
        Scenario {
            label: "bots, 70 ms each way, steady, begun together",
            hosts: [HostScript::BOT, HostScript::BOT],
            paths: [steady, steady],
            stall_together: false,
            settings: default_settings,
        },
        bots_over("bots, 70 ms steady, seat 1 begins a trip late", steady),
        bots_over("bots, 67 to 80 ms, seat 1 a trip late", LONG_PATH),
        Scenario {
            label: "bots, 67 to 80 ms, a trip late, clocks 200 parts per million apart",
            hosts: [
                HostScript {
                    clock_parts_per_million: 200,
                    ..HostScript::BOT
                },
                beginning_a_trip_late(HostScript::BOT, LONG_PATH),
            ],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        bots_over("bots, the bursty path, a trip late", BURSTY_PATH),
        Scenario {
            stall_together: true,
            ..bots_over("bots, the bursty path held both ways at once, a trip late", BURSTY_PATH)
        },
        bots_over("bots, the worse path, a trip late", WORSE_PATH),
        Scenario {
            stall_together: true,
            ..bots_over("bots, the worse path held both ways at once, a trip late", WORSE_PATH)
        },
        Scenario {
            label: "bots, 67 to 80 ms, a trip late, seat 0 stops 50 ms every second or so",
            hosts: [
                hiccuping(HostScript::BOT, 1, 50),
                beginning_a_trip_late(HostScript::BOT, LONG_PATH),
            ],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "bots, 67 to 80 ms, a trip late, seat 0 stops 150 ms every 3 s or so and drops ticks",
            hosts: [
                hiccuping(HostScript::BOT, 3, 150),
                beginning_a_trip_late(HostScript::BOT, LONG_PATH),
            ],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "bots, 67 to 80 ms, a trip late, seat 0 goes quiet 2 s every 20 s or so",
            hosts: [
                hiccuping(HostScript::BOT, 20, 2_000),
                beginning_a_trip_late(HostScript::BOT, LONG_PATH),
            ],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "bots, 67 to 80 ms, a trip late, seat 0 goes quiet 4 s every 20 s or so",
            hosts: [
                hiccuping(HostScript::BOT, 20, 4_000),
                beginning_a_trip_late(HostScript::BOT, LONG_PATH),
            ],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "bots, the bursty path, a trip late, seat 0 stops 50 ms every second or so",
            hosts: [
                hiccuping(HostScript::BOT, 1, 50),
                beginning_a_trip_late(HostScript::BOT, BURSTY_PATH),
            ],
            paths: [BURSTY_PATH, BURSTY_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "games at 60 Hz that send on the next frame, 67 to 80 ms, a trip late",
            hosts: [game(0), beginning_a_trip_late(game(150), LONG_PATH)],
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "games at 60 Hz that send on the same frame, 67 to 80 ms, a trip late",
            hosts: [game(0), beginning_a_trip_late(game(150), LONG_PATH)].map(sending_on_the_same_frame),
            paths: [LONG_PATH, LONG_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "games at 60 Hz that send on the next frame, the bursty path, a trip late",
            hosts: [game(0), beginning_a_trip_late(game(150), BURSTY_PATH)],
            paths: [BURSTY_PATH, BURSTY_PATH],
            stall_together: false,
            settings: default_settings,
        },
        Scenario {
            label: "games at 60 Hz that send on the same frame, the bursty path, a trip late",
            hosts: [game(0), beginning_a_trip_late(game(150), BURSTY_PATH)].map(sending_on_the_same_frame),
            paths: [BURSTY_PATH, BURSTY_PATH],
            stall_together: false,
            settings: default_settings,
        },
    ];
    let worse_settings: [(&'static str, u32, u32); 2] = [
        ("bots, the worse path, window 12, delay 2", 12, 2),
        ("bots, the worse path, window 12, delay 3", 12, 3),
    ];
    for (label, prediction_window, input_delay) in worse_settings {
        scenarios.push(Scenario {
            settings: SessionSettings {
                prediction_window,
                input_delay,
                ..default_settings
            },
            ..bots_over(label, WORSE_PATH)
        });
    }
    let other_settings: [(&'static str, u32, u32); 5] = [
        ("bots, the bursty path, window 10, delay 2", 10, 2),
        ("bots, the bursty path, window 12, delay 2", 12, 2),
        ("bots, the bursty path, window 16, delay 2", 16, 2),
        ("bots, the bursty path, window 8, delay 3", 8, 3),
        ("bots, the bursty path, window 12, delay 3", 12, 3),
    ];
    for (label, prediction_window, input_delay) in other_settings {
        scenarios.push(Scenario {
            settings: SessionSettings {
                prediction_window,
                input_delay,
                ..default_settings
            },
            ..bots_over(label, BURSTY_PATH)
        });
    }
    for scenario in &scenarios {
        show(scenario, &play_every_seed(scenario));
    }
}

/// A trip of `one_way` milliseconds, give or take ten, or as much as a trip that short allows.
fn mild_path(one_way: u64) -> PathScript {
    /// The trip varies by this much either way.
    const MILD_JITTER_MILLISECONDS: u64 = 10;
    let either_way = MILD_JITTER_MILLISECONDS.min(one_way - 1);
    PathScript {
        trip_microseconds: milliseconds(one_way - either_way),
        jitter_microseconds: milliseconds(2 * either_way),
        ..PathScript::steady(0)
    }
}

/// The conditions a match is played under, for each length of trip.
fn conditions(one_way: u64) -> Vec<(&'static str, [HostScript; 2], PathScript)> {
    let bots = [HostScript::BOT, HostScript::BOT];
    let mild = mild_path(one_way);
    let held_back = PathScript {
        stall_every_microseconds: BURSTY_PATH.stall_every_microseconds,
        stall_microseconds: BURSTY_PATH.stall_microseconds,
        ..mild
    };
    let losing = |loss_percent: u32| PathScript { loss_percent, ..mild };
    // Everything is lost for a tenth of a second on average, every two seconds or so: one
    // datagram in twenty, several in a row.
    let losing_in_bursts = PathScript {
        loss_burst_every_microseconds: 2 * MICROSECONDS_PER_SECOND,
        loss_burst_microseconds: milliseconds(100),
        ..mild
    };
    vec![
        ("steady", bots, PathScript::steady(one_way)),
        ("mild jitter", bots, mild),
        ("held back in bursts", bots, held_back),
        ("2% lost", bots, losing(2)),
        ("10% lost", bots, losing(10)),
        ("lost in bursts", bots, losing_in_bursts),
        (
            "a host stops 50 ms",
            [hiccuping(HostScript::BOT, 1, 50), HostScript::BOT],
            mild,
        ),
        (
            "clocks 0.1% apart",
            [
                HostScript {
                    clock_parts_per_million: A_THOUSANDTH_FAST,
                    ..HostScript::BOT
                },
                HostScript::BOT,
            ],
            mild,
        ),
    ]
}

/// One row of a table: what both seats saw, a seat and a minute.
fn show_row(label: &str, totals: &[HostCounts; 2]) {
    /// Seats and seeds the counts were summed over, and minutes in a match.
    const SEAT_MATCHES: f64 = (2 * SEEDS.len()) as f64;
    const MATCH_MINUTES: f64 = MATCH_SECONDS as f64 / 60.0;
    let mut both = HostCounts::default();
    for counts in totals {
        both.add(counts);
    }
    let a_minute = |count: u32| f64::from(count) / SEAT_MATCHES / MATCH_MINUTES;
    println!(
        "| {label} | {:.1} | {:.1} | {:.2} | {} | {:.0} | {:.1} | {} |",
        a_minute(both.stalled),
        a_minute(both.skipped),
        both.mean_predicted(),
        both.predicted_percentile(95),
        a_minute(both.corrections),
        f64::from(both.replayed_ticks) / f64::from(both.corrections.max(1)),
        both.deepest_correction,
    );
}

const ROW_HEADER: &str = "stalls/min | skips/min | predicted avg | 95% | corrections/min | depth avg | deepest";

#[test]
#[ignore = "a study that prints; see the file's notes"]
fn the_conditions_players_meet() {
    println!("| one way, condition | {ROW_HEADER} |");
    for one_way in [5, 30, 70, 110, 150] {
        for (condition, hosts, path) in conditions(one_way) {
            let scenario = Scenario {
                label: condition,
                hosts: [hosts[0], beginning_a_trip_late(hosts[1], path)],
                paths: [path, path],
                stall_together: false,
                settings: SessionSettings::default(),
            };
            // `play` holds every match to the run that never predicts: a row printed is a row
            // whose peers ended in the same state.
            show_row(&format!("{one_way} ms, {condition}"), &play_every_seed(&scenario));
        }
    }
}

#[test]
#[ignore = "a study that prints; see the file's notes"]
fn what_the_input_delay_and_the_window_buy() {
    println!("| one way, path, delay, window | {ROW_HEADER} |");
    for one_way in [5, 30, 70, 110, 150] {
        for (condition, hosts, path) in conditions(one_way) {
            if !matches!(condition, "mild jitter" | "held back in bursts") {
                continue;
            }
            for (input_delay, prediction_window) in [
                (0, 8),
                (1, 8),
                (2, 8),
                (3, 8),
                (4, 8),
                (5, 8),
                (2, 12),
                (3, 12),
                (4, 12),
            ] {
                let scenario = Scenario {
                    label: condition,
                    hosts: [hosts[0], beginning_a_trip_late(hosts[1], path)],
                    paths: [path, path],
                    stall_together: false,
                    settings: SessionSettings {
                        input_delay,
                        prediction_window,
                        ..SessionSettings::default()
                    },
                };
                let label = format!("{one_way} ms, {condition}, {input_delay}, {prediction_window}");
                show_row(&label, &play_every_seed(&scenario));
            }
        }
    }
}
