use mugen_random::Random;
use mugen_text::TextFile;

use crate::*;

/// Six characters: three of order 1, one of order 2 on its own stage, one of order 3 and one
/// that never fights. One team of order 1 against teams of the computer's, two of order 2 and one
/// of order 3.
const SELECT_DEF: &str = "\
[Characters]
a, stages/a.def
b, random
c
boss, stages/boss.def, includestage=0, order=2, music=sound/boss.ogg
last, stages/a.def, order=3
never, stages/a.def, order=0
[ExtraStages]
stages/extra.def
[Options]
arcade.maxmatches = 2, 1, 1
team.maxmatches = 1, 2, 1
";

fn data(select_def: &str) -> SelectData {
    let file = SelectFile::from_text(&TextFile::parse(select_def), mugen_text::NO_LANGUAGE);
    let characters = file
        .character_lines()
        .map(|line| {
            let text = "[Files]\nsprite = a.sff\npal1 = a.act\npal2 = b.act\n";
            SelectCharacter::from_text(&line.definition_path, &TextFile::parse(text), mugen_text::NO_LANGUAGE)
        })
        .collect();
    let stage = |path: &String| SelectStage::from_text(path, &TextFile::parse(""), mugen_text::NO_LANGUAGE);
    let stages = file.stage_paths().iter().map(stage).collect();
    let arcade_only = file.arcade_only_stage_paths().iter().map(stage).collect();
    let start = SelectStage::from_text("stages/start.def", &TextFile::parse(""), mugen_text::NO_LANGUAGE);
    SelectData::new(4, 4, &file, characters, stages, arcade_only, start)
}

fn name(data: &SelectData, character: CharacterReference) -> &str {
    &data.characters[character.0].definition_path
}

#[test]
fn opponents_come_by_order_as_many_as_max_matches_allows() {
    let data = data(SELECT_DEF);
    let mut random = Random::new(1_234_567);
    for _ in 0..50 {
        let roster = ArcadeRoster::new(&data, &mut random);
        let names: Vec<&str> = roster.opponents.iter().map(|&opponent| name(&data, opponent)).collect();
        assert_eq!(names.len(), 4, "two of order 1, then one each of 2 and 3: {names:?}");
        assert!(names[..2]
            .iter()
            .all(|name| ["chars/a/a.def", "chars/b/b.def", "chars/c/c.def"].contains(name)));
        assert_ne!(names[0], names[1], "no character comes twice");
        assert_eq!(names[2..], ["chars/boss/boss.def", "chars/last/last.def"]);
    }
}

#[test]
fn the_draw_within_an_order_is_random() {
    let data = data(SELECT_DEF);
    // One generator for every run, as the game has: a small seed's first numbers are small.
    let mut random = Random::new(1_234_567);
    let firsts: std::collections::HashSet<CharacterReference> = (0..50)
        .map(|_| ArcadeRoster::new(&data, &mut random).opponents[0])
        .collect();
    assert_eq!(firsts.len(), 3, "each order-1 character comes first sometimes");
}

#[test]
fn each_match_is_on_its_opponents_stage_with_its_music_and_number() {
    let data = data(SELECT_DEF);
    let mut random = Random::new(3);
    let mut run = ArcadeRun::new(0, &data, &mut random).unwrap();
    let person = SelectedCharacter {
        reference: CharacterReference(0),
        palette: 0,
    };
    let mut numbers = Vec::new();
    loop {
        let parameters = run.parameters(&data, person, 5, false, &mut random);
        let opponent = run.current.opponent;
        let stage = &data.stages[parameters.selected_stage.0].definition_path;
        match name(&data, opponent) {
            "chars/boss/boss.def" => assert_eq!(stage, "stages/boss.def", "the boss's own stage"),
            "chars/a/a.def" | "chars/last/last.def" => assert_eq!(stage, "stages/a.def"),
            _ => assert_ne!(stage, "stages/boss.def", "a random stage is an offered one"),
        }
        assert_eq!(parameters.leader(0).character, person);
        assert_eq!(parameters.leader(1).character.reference, opponent);
        assert_eq!(parameters.leader(0).played_by, PlayedBy::Person { input: 0 });
        assert_eq!(parameters.leader(1).played_by, PlayedBy::Computer { level: 5 });
        assert_eq!(parameters.home_side, 1, "the computer's side is home");
        assert_eq!(parameters.music_from, Some(opponent));
        numbers.push(parameters.match_number.unwrap());
        assert_eq!(run.is_last_match(), numbers.len() == 4);
        if !run.win(&data, &mut random) {
            break;
        }
    }
    assert_eq!(numbers, [1, 2, 3, 4]);
    let boss = data
        .arcade
        .iter()
        .find(|line| line.order == 2)
        .and_then(|line| line.music.clone());
    assert_eq!(boss.as_deref(), Some("sound/boss.ogg"));
}

#[test]
fn a_mirror_match_takes_another_palette() {
    let data = data("[Characters]\nkfm\n[Options]\narcade.maxmatches = 1\n");
    let mut random = Random::new(1);
    let run = ArcadeRun::new(1, &data, &mut random).unwrap();
    let person = SelectedCharacter {
        reference: CharacterReference(0),
        palette: 0,
    };
    let parameters = run.parameters(&data, person, 4, false, &mut random);
    assert_eq!(parameters.leader(1).character, person);
    assert_eq!(parameters.leader(0).character.reference, person.reference);
    assert_eq!(
        parameters.leader(0).character.palette,
        1,
        "the first palette is the player's"
    );
    assert_eq!([0, 1].map(|side| parameters.leader(side).played_by.ai_level()), [4, 0]);
    assert_eq!(parameters.home_side, 0);
}

#[test]
fn with_nobody_allowed_one_opponent_is_still_drawn() {
    let mut random = Random::new(5);
    let none = data_with_options("arcade.maxmatches = 0\n");
    for _ in 0..20 {
        let run = ArcadeRun::new(0, &none, &mut random).unwrap();
        let drawn = names(&none, &run.roster.opponents);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert!(ORDER_ONE.contains(&drawn[0].as_str()));
        assert!(run.is_last_match());
    }
    let never = data("[Characters]\nnever, order=0\n[Options]\narcade.maxmatches = 1\n");
    let run = ArcadeRun::new(0, &never, &mut random).unwrap();
    assert_eq!(
        names(&never, &run.roster.opponents),
        ["chars/never/never.def"],
        "whatever its order"
    );
    let teams = ArcadeRun::against(0, team(TeamMode::Turns, 3), &none, &mut random).unwrap();
    assert_eq!(teams.roster.opponents.len(), 3, "one team");
    assert!(
        ArcadeRun::new(
            0,
            &data("[Characters]\n[Options]\narcade.maxmatches = 1\n"),
            &mut random
        )
        .is_none(),
        "no run without characters"
    );
}

fn names(data: &SelectData, characters: &[CharacterReference]) -> Vec<String> {
    characters
        .iter()
        .map(|&character| name(data, character).to_string())
        .collect()
}

fn team(mode: TeamMode, character_count: usize) -> TeamChoice {
    TeamChoice { mode, character_count }
}

const ORDER_ONE: [&str; 3] = ["chars/a/a.def", "chars/b/b.def", "chars/c/c.def"];

#[test]
fn team_maxmatches_is_read_beside_arcades() {
    let file = SelectFile::from_text(&TextFile::parse(SELECT_DEF), mugen_text::NO_LANGUAGE);
    assert_eq!(file.arcade_max_matches, [2, 1, 1]);
    assert_eq!(file.team_max_matches, [1, 2, 1]);
    assert_eq!(data(SELECT_DEF).team_max_matches, [1, 2, 1]);
}

/// Three characters of order 1, with `options`.
fn data_with_options(options: &str) -> SelectData {
    data(&format!("[Characters]\na\nb\nc\n[Options]\n{options}"))
}

#[test]
fn a_computer_alone_is_drawn_by_arcade_maxmatches_even_in_team_arcade() {
    let data = data(SELECT_DEF);
    let run = ArcadeRun::against(0, TeamChoice::SINGLE, &data, &mut Random::new(9)).unwrap();
    assert_eq!(run.roster.opponents.len(), 4, "arcade.maxmatches' 2, 1 and 1");
    let teams = ArcadeRun::against(0, team(TeamMode::Simul, 2), &data, &mut Random::new(9)).unwrap();
    assert_eq!(
        teams.roster.opponents.len(),
        6,
        "a team of two of each order: order 2's only character is drawn by its first of two"
    );
    let no_teams = data_with_options("arcade.maxmatches = 2\nteam.maxmatches = 0\n");
    let teams = ArcadeRun::against(0, team(TeamMode::Simul, 2), &no_teams, &mut Random::new(9)).unwrap();
    assert_eq!(
        teams.roster.opponents.len(),
        2,
        "with no team match allowed, one team is still drawn"
    );
}

#[test]
fn a_team_match_is_on_its_first_opponents_stage_with_its_music_and_palettes_reserved() {
    let data = data(
        "[Characters]\nkfm, stages/a.def, music=sound/kfm.ogg\nlast, stages/boss.def, order=2\nplayer, order=0\n\
         [Options]\nteam.maxmatches = 1, 1\n",
    );
    let mut random = Random::new(11);
    let mut run = ArcadeRun::against(1, team(TeamMode::Simul, 2), &data, &mut random).unwrap();
    let people = SelectedTeam::single(SelectedMember {
        character: SelectedCharacter {
            reference: CharacterReference(2),
            palette: 0,
        },
        played_by: PlayedBy::Person { input: 1 },
    });
    for (opponent, stage) in [(0, "stages/a.def"), (1, "stages/boss.def")] {
        let parameters = run.team_parameters(&data, people, 3, false, &mut random);
        let opponent = CharacterReference(opponent);
        assert_eq!(run.current.opponents(), [opponent; 2], "a character alone in its order");
        assert_eq!(run.current.opponent, opponent);
        assert_eq!(data.stages[parameters.selected_stage.0].definition_path, stage);
        assert_eq!(parameters.music_from, Some(opponent));
        assert_eq!(parameters.match_number, Some(run.current.number));
        assert_eq!(parameters.home_side, 0, "the computer's side is home");
        let palettes: Vec<u8> = parameters.teams[0]
            .members()
            .iter()
            .map(|member| member.character.palette)
            .collect();
        assert_eq!(palettes, [0, 1], "the second takes the next palette");
        run.win(&data, &mut random);
    }
}

/// Runs drawn one after another from one generator, as a session draws them.
const RUNS: usize = 200;

fn order_of(data: &SelectData, character: CharacterReference) -> i32 {
    data.arcade[character.0].order
}

/// Every run's teams, `RUNS` of them, against the computer's teams of `team_size`.
fn rosters(data: &SelectData, team_size: usize, seed: i32) -> Vec<Vec<Vec<CharacterReference>>> {
    let mut random = Random::new(seed);
    (0..RUNS)
        .map(|_| {
            let roster = ArcadeRoster::for_teams(data, team_size, &data.team_max_matches, &mut random);
            assert_eq!(roster.opponents.len() % team_size, 0, "whole teams only");
            roster.opponents.chunks(team_size).map(<[_]>::to_vec).collect()
        })
        .collect()
}

#[test]
fn a_character_alone_in_its_order_makes_up_its_team_by_itself_once() {
    let data = data("[Characters]\nsolo\n[Options]\nteam.maxmatches = 3\n");
    for teams in rosters(&data, 2, 21) {
        assert_eq!(
            teams,
            [[CharacterReference(0); 2]],
            "one team, its only character twice; then the order has nobody left"
        );
    }
}

#[test]
fn a_team_short_of_characters_takes_those_left_and_fills_from_its_whole_order() {
    let data = data_with_options("team.maxmatches = 2\n");
    let mut filled = std::collections::HashSet::new();
    for teams in rosters(&data, 2, 22) {
        assert_eq!(teams.len(), 2, "four opponents: {teams:?}");
        let [first, second] = [&teams[0], &teams[1]];
        assert_ne!(first[0], first[1], "the first team's characters are all different");
        let left_out = (0..3)
            .map(CharacterReference)
            .find(|character| !first.contains(character))
            .unwrap();
        assert_eq!(second[0], left_out, "the second team takes the character left");
        assert!(second[1].0 < 3, "its other place is a character of the order");
        filled.insert(second[1]);
        let fought: std::collections::HashSet<_> = teams.iter().flatten().collect();
        assert_eq!(fought.len(), 3, "every character of the order comes");
    }
    assert_eq!(filled.len(), 3, "the filled place is drawn from the whole order");
}

#[test]
fn an_order_whose_characters_are_all_drawn_gives_no_more_matches() {
    let data = data_with_options("team.maxmatches = 2\n");
    for teams in rosters(&data, 3, 23) {
        assert_eq!(teams.len(), 1, "one team of three, not two: {teams:?}");
        let mut team = teams[0].clone();
        team.sort_by_key(|character| character.0);
        assert_eq!(team, (0..3).map(CharacterReference).collect::<Vec<_>>());
    }
}

#[test]
fn a_filled_place_never_takes_a_character_of_another_order() {
    let data = data(
        "[Characters]\na\nb\nc\nd\nboss, order=2\nlieutenant, order=2\nlast, order=3\nnever, order=0\n\
         [Options]\nteam.maxmatches = 3, 2, 2\n",
    );
    for team_size in 2..=MOST_TEAM_MEMBERS {
        for teams in rosters(&data, team_size, 24) {
            let orders: Vec<i32> = teams.iter().map(|team| order_of(&data, team[0])).collect();
            assert!(orders.windows(2).all(|pair| pair[0] <= pair[1]), "by order: {orders:?}");
            assert!(orders.contains(&3), "every order with characters fights");
            for team in &teams {
                let order = order_of(&data, team[0]);
                assert!(
                    team.iter().all(|&member| order_of(&data, member) == order),
                    "{team:?} keeps to its order"
                );
            }
        }
    }
}

#[test]
fn opponents_are_always_whole_teams_and_alone_never_come_twice() {
    let select_data = data(SELECT_DEF);
    let crowded = data(
        "[Characters]\na\nb\nc\nd\ne\nboss, order=2\nlieutenant, order=2\nlast, order=3\n\
         [Options]\narcade.maxmatches = 9, 9, 9\nteam.maxmatches = 4, 3, 2\n",
    );
    for select in [&select_data, &crowded] {
        for team_size in 1..=MOST_TEAM_MEMBERS {
            // `rosters` checks the whole teams.
            rosters(select, team_size, 25);
        }
        let mut random = Random::new(26);
        for _ in 0..RUNS {
            let opponents = ArcadeRoster::new(select, &mut random).opponents;
            let distinct: std::collections::HashSet<_> = opponents.iter().collect();
            assert_eq!(distinct.len(), opponents.len(), "{opponents:?}");
        }
    }
    let mut random = Random::new(27);
    let alone = ArcadeRoster::new(&crowded, &mut random).opponents;
    assert_eq!(alone.len(), 8, "every character once, though more matches are allowed");
}
