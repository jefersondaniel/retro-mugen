//! A character's state code as text, and compiled: what examples and tests evaluate until
//! state files have a reader of their own.

use std::path::Path;

use mugen_expressions::{parse_expression, Names, Node, ProgramBuilder, StateProgram, TriggerLine, TriggerProgram};

/// One state's controllers, each a list of `trigger`s with their group.
pub struct StateText {
    pub number: i32,
    pub controllers: Vec<Vec<(u16, String)>>,
}

#[derive(Default)]
pub struct StateCode {
    pub commands: Vec<String>,
    pub states: Vec<StateText>,
}

/// A character's code, ready to run.
pub struct CompiledCode {
    pub program: TriggerProgram,
    pub states: Vec<(i32, StateProgram)>,
    pub command_count: usize,
    pub line_count: usize,
    pub failures: usize,
}

impl StateCode {
    /// Reads the plain form [`to_text`](Self::to_text) writes.
    pub fn from_text(text: &str) -> Self {
        let mut code = Self::default();
        for line in text.lines() {
            if let Some(command) = line.strip_prefix("C ") {
                code.commands.push(command.to_string());
            } else if let Some(number) = line.strip_prefix("S ") {
                code.states.push(StateText {
                    number: number.parse().unwrap_or(0),
                    controllers: Vec::new(),
                });
            } else if line == "K" {
                if let Some(state) = code.states.last_mut() {
                    state.controllers.push(Vec::new());
                }
            } else if let Some(rest) = line.strip_prefix("L ") {
                let (group, expression) = rest.split_once(' ').unwrap_or((rest, ""));
                if let Some(controller) = code.states.last_mut().and_then(|state| state.controllers.last_mut()) {
                    controller.push((group.parse().unwrap_or(0), expression.to_string()));
                }
            }
        }
        code
    }

    /// Reads what a character's `.def` names, with `game` as where shared files are found. The
    /// first file to load that defines a state wins.
    pub fn from_definition(game: &Path, definition: &Path) -> Option<Self> {
        let folder = definition.parent()?;
        let def = read_text(definition)?;
        let mut names = Vec::new();
        let mut section = String::new();
        let mut files = Vec::new();
        for line in def.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            if let Some(name) = line.strip_prefix('[').and_then(|rest| rest.split(']').next()) {
                section = name.trim().to_ascii_lowercase();
            } else if section == "files" {
                if let Some((key, value)) = line.split_once('=') {
                    files.push((key.trim().to_ascii_lowercase(), value.trim().to_string()));
                }
            }
        }
        for key in [
            "st", "st0", "st1", "st2", "st3", "st4", "st5", "st6", "st7", "st8", "st9", "cmd", "stcommon",
        ] {
            if let Some((_, value)) = files.iter().find(|(name, value)| name == key && !value.is_empty()) {
                names.push(value.trim_matches('"').replace('\\', "/"));
            }
        }
        let mut code = Self::default();
        for name in names {
            let path = [folder.join(&name), game.join("data").join(&name), game.join(&name)]
                .into_iter()
                .find(|path| path.is_file());
            if let Some(text) = path.and_then(|path| read_text(&path)) {
                code.read_state_file(&text);
            }
        }
        Some(code)
    }

    fn read_state_file(&mut self, text: &str) {
        enum Place {
            Elsewhere,
            Command,
            Controller(usize),
        }
        let mut place = Place::Elsewhere;
        let mut current: Option<usize> = None;
        for line in text.lines() {
            let line = line.split(';').next().unwrap_or("").trim();
            if let Some(header) = line.strip_prefix('[').and_then(|rest| rest.split(']').next()) {
                let header = header.trim().to_ascii_lowercase();
                place = Place::Elsewhere;
                if header == "command" {
                    place = Place::Command;
                } else if let Some(rest) = header.strip_prefix("statedef") {
                    let number: Option<i32> = rest
                        .trim()
                        .split(|c: char| c != '-' && !c.is_ascii_digit())
                        .next()
                        .and_then(|digits| digits.parse().ok());
                    current = None;
                    if let Some(number) = number {
                        if !self.states.iter().any(|state| state.number == number) {
                            self.states.push(StateText {
                                number,
                                controllers: Vec::new(),
                            });
                            current = Some(self.states.len() - 1);
                        }
                    }
                } else if header.starts_with("state ") {
                    if let Some(state) = current {
                        self.states[state].controllers.push(Vec::new());
                        place = Place::Controller(state);
                    }
                }
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match place {
                Place::Command if key == "name" => {
                    let name = value.trim_matches('"').to_string();
                    if !self.commands.contains(&name) {
                        self.commands.push(name);
                    }
                }
                Place::Controller(state) => {
                    let group = if key == "triggerall" {
                        Some(0)
                    } else {
                        key.strip_prefix("trigger")
                            .and_then(|digits| digits.parse::<u16>().ok())
                    };
                    if let (Some(group), Some(controller)) = (group, self.states[state].controllers.last_mut()) {
                        controller.push((group, value.to_string()));
                    }
                }
                _ => {}
            }
        }
    }

    /// Everything as a plain text, which can be taken to a device or a browser.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for command in &self.commands {
            text.push_str(&format!("C {command}\n"));
        }
        for state in &self.states {
            text.push_str(&format!("S {}\n", state.number));
            for controller in &state.controllers {
                text.push_str("K\n");
                let last = controller.iter().map(|line| line.0).max().unwrap_or(0);
                for group in 0..=last {
                    for line in controller.iter().filter(|line| line.0 == group) {
                        text.push_str(&format!("L {} {}\n", line.0, line.1));
                    }
                }
            }
        }
        text
    }

    /// Compiles it. An expression that doesn't load counts as false, and is counted.
    pub fn compile(&self) -> CompiledCode {
        let mut names = Names::new(self.commands.iter().cloned());
        let mut builder = ProgramBuilder::new();
        let mut states = Vec::new();
        let mut number = 0;
        let (mut line_count, mut failures) = (0, 0);
        for state in &self.states {
            states.push((state.number, builder.begin_state()));
            for controller in &state.controllers {
                let mut lines = Vec::with_capacity(controller.len());
                for (group, expression) in controller {
                    line_count += 1;
                    let node = parse_expression(expression, &mut names).unwrap_or_else(|_| {
                        failures += 1;
                        Node::Int(0)
                    });
                    lines.push(TriggerLine { group: *group, node });
                }
                if builder.add_controller(number, &lines).is_err() {
                    failures += 1;
                }
                number += 1;
            }
            if builder.end_state().is_err() {
                failures += 1;
            }
        }
        CompiledCode {
            program: builder.build(&names),
            states,
            command_count: names.commands().len(),
            line_count,
            failures,
        }
    }
}

impl CompiledCode {
    pub fn state_index(&self, number: i32) -> Option<usize> {
        self.states.iter().position(|state| state.0 == number)
    }

    /// The ordinary states a fighter is found in, as far as this character has them.
    pub fn state_cycle(&self) -> Vec<(i32, usize)> {
        const STATES: [i32; 40] = [
            0, 0, 0, 0, 10, 11, 12, 20, 21, 40, 41, 50, 52, 100, 120, 130, 140, 150, 151, 200, 210, 220, 230, 240, 400,
            410, 420, 600, 610, 630, 1000, 1100, 5000, 5010, 5030, 5040, 5050, 5100, 5110, 5120,
        ];
        STATES
            .iter()
            .filter_map(|number| self.state_index(*number).map(|index| (*number, index)))
            .collect()
    }
}

fn read_text(path: &Path) -> Option<String> {
    // These files are often Latin-1, and nothing here cares about more than ASCII.
    std::fs::read(path)
        .ok()
        .map(|bytes| bytes.iter().map(|byte| *byte as char).collect())
}
