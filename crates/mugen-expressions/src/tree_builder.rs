//! [`parse_expression`]: from an expression's text to a [`Node`].
//!
//! Operators climb by precedence, and each trigger reads its own text, as M.U.G.E.N's
//! irregular syntax (`AnimElem = 3, >= 2`, `Vel X`, `Enemy, HitDefAttr = SC, NA`) doesn't
//! fit any one grammar. Everything here is refused or accepted at load time, so a fight never
//! meets an expression it can't run.

use crate::tokenizer::{Infix, Number, Tokenizer};
use crate::{
    Axis, BinaryOperator, ConstKey, ExpressionError, HitAttributes, HitVarKey, IntegerRange, MathFunction, MoveType,
    NameOwner, Names, Node, ProjectileContact, Redirection, ScreenAxis, StageKey, StateType, TeamMode, Trigger,
    UnaryOperator, VariableKind,
};

/// What `NumExplod` and `NumTarget` count without an argument: every one, as `-1` asks for. With
/// no argument read, the machine would give them 0, which is an ID.
const EVERY_ONE: i32 = -1;

/// Makes the range an ordering such as `< 3` holds, from its bound.
type RangeFromBound = fn(i32) -> IntegerRange;

/// How tightly an operator binds. A larger number binds tighter.
mod precedence {
    pub const LOWEST: u8 = 0;
    pub const LOGICAL_OR: u8 = 1;
    pub const LOGICAL_XOR: u8 = 2;
    pub const LOGICAL_AND: u8 = 3;
    pub const BIT_OR: u8 = 4;
    pub const BIT_XOR: u8 = 5;
    pub const BIT_AND: u8 = 6;
    pub const ASSIGN: u8 = 7;
    pub const EQUALITY: u8 = 8;
    pub const ORDER: u8 = 9;
    pub const ADD: u8 = 10;
    pub const MULTIPLY: u8 = 11;
    pub const POWER: u8 = 12;
}

/// How deeply an expression may nest. Reading, checking and running an expression walk it by
/// recursion, so a line made to nest without end would run out of stack; a deeper one doesn't
/// load. Our own rule: the docs and Ikemen-GO set no limit, so this one is far above what anyone
/// writes. A level is each expression read on its own (the whole line, each pair of
/// parentheses, each argument, and the right side of each operator), each operator written
/// before a value and each `!` after one, and each operator after the first value of a run like
/// `a + b + c`, which puts what came before it one level further down.
pub const MAXIMUM_NESTING: usize = 256;

/// Reads a whole value as one expression.
pub fn parse_expression(text: &str, names: &mut Names) -> Result<Node, ExpressionError> {
    let mut builder = TreeBuilder::new(text, names);
    let node = builder.expression(precedence::LOWEST)?;
    builder.expect_end()?;
    Ok(node)
}

/// Reads a value holding several expressions split by commas, as parameters do
/// (`pos = 10, var(1)`). Empty parts are absent.
pub fn parse_expression_list(text: &str, names: &mut Names) -> Result<Vec<Option<Node>>, ExpressionError> {
    let mut builder = TreeBuilder::new(text, names);
    let mut nodes = Vec::new();
    loop {
        match builder.tokenizer.peek() {
            None => {
                nodes.push(None);
                break;
            }
            Some(b',') => nodes.push(None),
            Some(_) => nodes.push(Some(builder.expression(precedence::LOWEST)?)),
        }
        if !builder.tokenizer.accept(b',') {
            builder.expect_end()?;
            break;
        }
    }
    Ok(nodes)
}

struct TreeBuilder<'a, 'names> {
    tokenizer: Tokenizer<'a>,
    names: &'names mut Names,
    depth: usize,
}

impl<'a, 'names> TreeBuilder<'a, 'names> {
    fn new(text: &'a str, names: &'names mut Names) -> Self {
        Self {
            tokenizer: Tokenizer::new(text),
            names,
            depth: 0,
        }
    }

    fn expect_end(&mut self) -> Result<(), ExpressionError> {
        if self.tokenizer.at_end() {
            Ok(())
        } else {
            Err(self.tokenizer.error("unexpected text after the expression"))
        }
    }

    /// One more level of nesting, refused past [`MAXIMUM_NESTING`]. Whoever goes down a level puts
    /// the depth back as it found it on the way out.
    fn enter(&mut self) -> Result<(), ExpressionError> {
        self.depth += 1;
        if self.depth > MAXIMUM_NESTING {
            return Err(self.tokenizer.error("the expression nests too deeply"));
        }
        Ok(())
    }

    /// Operators that bind at least as tightly as `minimum`, from left to right.
    fn expression(&mut self, minimum: u8) -> Result<Node, ExpressionError> {
        let outside = self.depth;
        self.enter()?;
        let (mut left, mut assignable) = self.unary()?;
        while let Some(next) = self.tokenizer.peek_infix() {
            let binding = binding_of(next.infix);
            if binding < minimum {
                break;
            }
            self.enter()?;
            self.tokenizer.position += next.length;
            left = match next.infix {
                Infix::Assign => {
                    if !assignable {
                        return Err(self.tokenizer.error(":= needs a var or fvar on its left"));
                    }
                    self.assignment(left)?
                }
                Infix::Binary(operator @ (BinaryOperator::Equal | BinaryOperator::NotEqual)) => {
                    self.equality(left, operator == BinaryOperator::NotEqual)?
                }
                Infix::Binary(operator) => {
                    let right = self.expression(binding + 1)?;
                    Node::Binary {
                        operator,
                        left: Box::new(left),
                        right: Box::new(right),
                    }
                }
            };
            assignable = false;
        }
        self.depth = outside;
        Ok(left)
    }

    /// The right of `:=`, which binds to the right.
    fn assignment(&mut self, target: Node) -> Result<Node, ExpressionError> {
        let value = self.expression(precedence::ASSIGN)?;
        let Node::Read { trigger, mut arguments } = target else {
            return Err(self.tokenizer.error(":= needs a var or fvar on its left"));
        };
        let kind = match trigger {
            Trigger::Variable => VariableKind::Int,
            Trigger::FloatVariable => VariableKind::Float,
            _ => return Err(self.tokenizer.error(":= needs a var or fvar on its left")),
        };
        let index = arguments
            .pop()
            .ok_or_else(|| self.tokenizer.error("var needs an index"))?;
        Ok(Node::Assign {
            kind,
            index: Box::new(index),
            value: Box::new(value),
        })
    }

    /// The right of `=` or `!=`: an interval, or a value. `x = (a)` is a group and
    /// `x = (a, b)` an interval, so a `(` has to be read to find out.
    fn equality(&mut self, left: Node, negated: bool) -> Result<Node, ExpressionError> {
        let binding = precedence::EQUALITY + 1;
        let start = self.tokenizer.position;
        match self.tokenizer.peek() {
            Some(b'[') => {
                self.tokenizer.position += 1;
                self.interval(left, false, negated)
            }
            Some(b'(') => {
                let inside = self.tokenizer.position + 1;
                let depth = self.depth;
                self.tokenizer.position = inside;
                let is_interval = self.expression(precedence::LOWEST).is_ok() && self.tokenizer.peek() == Some(b',');
                self.depth = depth;
                if is_interval {
                    self.tokenizer.position = inside;
                    self.interval(left, true, negated)
                } else {
                    self.tokenizer.position = start;
                    self.equal_to_value(left, binding, negated)
                }
            }
            _ => self.equal_to_value(left, binding, negated),
        }
    }

    fn equal_to_value(&mut self, left: Node, binding: u8, negated: bool) -> Result<Node, ExpressionError> {
        let right = self.expression(binding)?;
        let operator = if negated {
            BinaryOperator::NotEqual
        } else {
            BinaryOperator::Equal
        };
        Ok(Node::Binary {
            operator,
            left: Box::new(left),
            right: Box::new(right),
        })
    }

    /// The rest of an interval, its opening already taken. Only the end of a value can
    /// come after it: `x = [1, 2] && y` doesn't load, and `(x = [1, 2]) && y` does.
    fn interval(&mut self, value: Node, low_open: bool, negated: bool) -> Result<Node, ExpressionError> {
        let low = self.expression(precedence::LOWEST)?;
        self.tokenizer.expect(b',')?;
        let high = self.expression(precedence::LOWEST)?;
        let high_open = match self.tokenizer.peek() {
            Some(b']') => false,
            Some(b')') => true,
            _ => return Err(self.tokenizer.error("expected the end of an interval")),
        };
        self.tokenizer.position += 1;
        if !matches!(self.tokenizer.peek(), None | Some(b')' | b',')) {
            return Err(self.tokenizer.error("only the end of a value can follow an interval"));
        }
        Ok(Node::Interval {
            value: Box::new(value),
            low: Box::new(low),
            high: Box::new(high),
            low_open,
            high_open,
            negated,
        })
    }

    /// A value with the operators written before and after it. The answer also says whether
    /// it is a bare `var` or `fvar`, which is all `:=` accepts.
    fn unary(&mut self) -> Result<(Node, bool), ExpressionError> {
        let (value, assignable) = self.prefixed()?;
        self.postfix_nots(value, assignable)
    }

    /// A value with the operators written before it, which bind right to left: `-!0` is `-(!0)`.
    fn prefixed(&mut self) -> Result<(Node, bool), ExpressionError> {
        match self.tokenizer.peek() {
            Some(b'!') if self.tokenizer.peek_second() != Some(b'=') => self.unary_operator(UnaryOperator::LogicalNot),
            Some(b'~') => self.unary_operator(UnaryOperator::BitNot),
            Some(b'-') => {
                let digit_follows = matches!(self.tokenizer.peek_second(), Some(b'0'..=b'9' | b'.'));
                if digit_follows {
                    self.tokenizer.position += 1;
                    self.number(true).map(|number| (number, false))
                } else {
                    self.unary_operator(UnaryOperator::Negate)
                }
            }
            _ => self.primary(),
        }
    }

    /// `MoveHit !`: a `!` written after a value, and not followed by `=`, is a logical not,
    /// and it can repeat. Operators can follow it. Follows Ikemen-GO: it applies to the value
    /// with the operators written before it, so `-time !` is `!(-time)`. What it gives can't be
    /// assigned to.
    fn postfix_nots(&mut self, mut value: Node, mut assignable: bool) -> Result<(Node, bool), ExpressionError> {
        let outside = self.depth;
        while self.tokenizer.peek() == Some(b'!') && self.tokenizer.peek_second() != Some(b'=') {
            self.enter()?;
            self.tokenizer.position += 1;
            value = Node::Unary {
                operator: UnaryOperator::LogicalNot,
                operand: Box::new(value),
            };
            assignable = false;
        }
        self.depth = outside;
        Ok((value, assignable))
    }

    fn unary_operator(&mut self, operator: UnaryOperator) -> Result<(Node, bool), ExpressionError> {
        self.tokenizer.position += 1;
        let outside = self.depth;
        self.enter()?;
        let (operand, _) = self.prefixed()?;
        self.depth = outside;
        Ok((
            Node::Unary {
                operator,
                operand: Box::new(operand),
            },
            false,
        ))
    }

    fn number(&mut self, negative: bool) -> Result<Node, ExpressionError> {
        Ok(match self.tokenizer.read_number(negative)? {
            Number::Int(value) => Node::Int(value),
            Number::Float(value) => Node::Float(value),
        })
    }

    fn primary(&mut self) -> Result<(Node, bool), ExpressionError> {
        match self.tokenizer.peek() {
            None => Err(self.tokenizer.error("expected a value")),
            Some(b'(') => {
                self.tokenizer.position += 1;
                let node = self.expression(precedence::LOWEST)?;
                self.tokenizer.expect(b')')?;
                Ok((node, false))
            }
            Some(b'0'..=b'9' | b'.') => self.number(false).map(|node| (node, false)),
            Some(byte) if byte.is_ascii_alphabetic() || byte == b'_' => {
                let word = self.tokenizer.read_word().to_ascii_lowercase();
                if let Some(redirection) = redirection_named(&word) {
                    return self.redirected(redirection).map(|node| (node, false));
                }
                let node = self.trigger(&word)?;
                let assignable = matches!(
                    node,
                    Node::Read {
                        trigger: Trigger::Variable | Trigger::FloatVariable,
                        ..
                    }
                );
                Ok((node, assignable))
            }
            Some(_) => Err(self.tokenizer.error("expected a value")),
        }
    }

    /// `parent, time`. It applies to one trigger, and only a trigger can follow it.
    fn redirected(&mut self, redirection: Redirection) -> Result<Node, ExpressionError> {
        let argument = if self.tokenizer.accept(b'(') {
            if redirection == Redirection::Parent || redirection == Redirection::Root {
                return Err(self.tokenizer.error("this redirection takes no argument"));
            }
            // Follows Ikemen-GO: any expression, a float included, which is cut toward zero when
            // the redirection runs.
            let argument = self.expression(precedence::LOWEST)?;
            self.tokenizer.expect(b')')?;
            Some(Box::new(argument))
        } else {
            if redirection == Redirection::PlayerId {
                return Err(self.tokenizer.error("playerid needs an argument"));
            }
            None
        };
        self.tokenizer.expect(b',')?;
        let word = self.tokenizer.read_word().to_ascii_lowercase();
        if word.is_empty() {
            return Err(self.tokenizer.error("a redirection applies to a trigger"));
        }
        let read = self.trigger(&word)?;
        Ok(Node::Redirected {
            redirection,
            argument,
            read: Box::new(read),
        })
    }

    /// A trigger, whose name has been read in lower case.
    fn trigger(&mut self, name: &str) -> Result<Node, ExpressionError> {
        self.known_trigger(name)?
            .ok_or_else(|| self.tokenizer.error(format!("invalid trigger: {name}")))
    }

    /// The trigger called `name`, in lower case, read on from here, or `None` when no trigger is
    /// called that.
    ///
    /// # Reference
    ///
    /// - Names: `E`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number e, about 2.718282, as a float: the base of the natural logarithm, which
    /// [Exp](../exp/) raises and [Ln](../ln/) undoes.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Fade out]
    /// type = VarSet
    /// trigger1 = 1
    /// fv = 0
    /// value = E ** (-Time / 30.0)
    /// ```
    ///
    /// # Reference
    ///
    /// - Names: `Pi`
    /// - Origin: 1.1
    /// - Support: full
    ///
    /// The number pi, about 3.141593, as a float: half a turn in radians, the unit of
    /// [Sin](../sin/), [Cos](../cos/) and the other angle functions.
    ///
    /// ## Example
    ///
    /// ```ini
    /// [State 1000, Float up and down once a second]
    /// type = VelSet
    /// trigger1 = 1
    /// y = 2 * Sin(Time * 2 * Pi / 60)
    /// ```
    fn known_trigger(&mut self, name: &str) -> Result<Option<Node>, ExpressionError> {
        use Trigger as T;
        Ok(Some(match name {
            "ailevel" if self.names.tells_who_plays() => plain(T::ComputerLevel),
            "ailevel" => plain(T::AiLevel),
            "alive" => plain(T::Alive),
            "anim" => plain(T::Animation),
            "animtime" => plain(T::AnimationTime),
            "backedge" => plain(T::BackEdge),
            "backedgebodydist" => plain(T::BackEdgeBodyDistance),
            "backedgedist" => plain(T::BackEdgeDistance),
            "bottomedge" => plain(T::BottomEdge),
            "camerazoom" => plain(T::CameraZoom),
            "canrecover" => plain(T::CanRecover),
            "ctrl" => plain(T::Control),
            "drawgame" => plain(T::DrawGame),
            "e" => Node::Float(std::f32::consts::E),
            "facing" => plain(T::Facing),
            "frontedge" => plain(T::FrontEdge),
            "frontedgebodydist" => plain(T::FrontEdgeBodyDistance),
            "frontedgedist" => plain(T::FrontEdgeDistance),
            "gameheight" => plain(T::GameHeight),
            "gametime" => plain(T::GameTime),
            "gamewidth" => plain(T::GameWidth),
            "hitcount" => plain(T::HitCount),
            "hitfall" => plain(T::HitFall),
            "hitover" => plain(T::HitOver),
            "hitpausetime" => plain(T::HitPauseTime),
            "hitshakeover" => plain(T::HitShakeOver),
            "id" => plain(T::Id),
            "inguarddist" => plain(T::InGuardDistance),
            "ishometeam" => plain(T::IsHomeTeam),
            "leftedge" => plain(T::LeftEdge),
            "life" => plain(T::Life),
            "lifemax" => plain(T::LifeMaximum),
            "lose" => plain(T::Lose),
            "loseko" => plain(T::LoseKo),
            "losetime" => plain(T::LoseTime),
            "matchno" => plain(T::MatchNumber),
            "matchover" => plain(T::MatchOver),
            "movecontact" => plain(T::MoveContact),
            "moveguarded" => plain(T::MoveGuarded),
            "movehit" => plain(T::MoveHit),
            "movereversed" => plain(T::MoveReversed),
            "numenemy" => plain(T::EnemyCount),
            "numpartner" => plain(T::PartnerCount),
            "numproj" => plain(T::ProjectileCount),
            "p2life" => plain(T::OpponentLife),
            "p2stateno" => plain(T::OpponentStateNumber),
            "palno" => plain(T::PaletteNumber),
            "pi" => Node::Float(std::f32::consts::PI),
            "power" => plain(T::Power),
            "powermax" => plain(T::PowerMaximum),
            "prevstateno" => plain(T::PreviousStateNumber),
            "random" => plain(T::Random),
            "rightedge" => plain(T::RightEdge),
            "roundno" => plain(T::RoundNumber),
            "roundsexisted" => plain(T::RoundsExisted),
            "roundstate" => plain(T::RoundState),
            "screenheight" => plain(T::ScreenHeight),
            "screenwidth" => plain(T::ScreenWidth),
            // Not in the docs: see `Trigger::Standby`.
            "standby" => plain(T::Standby),
            "stateno" => plain(T::StateNumber),
            "teamside" => plain(T::TeamSide),
            "tickspersecond" => plain(T::TicksPerSecond),
            "time" | "statetime" => plain(T::Time),
            "topedge" => plain(T::TopEdge),
            "uniqhitcount" => plain(T::UniqueHitCount),
            "win" => plain(T::Win),
            "winko" => plain(T::WinKo),
            "winperfect" => plain(T::WinPerfect),
            "wintime" => plain(T::WinTime),

            "pos" => self.axis(T::Position)?,
            "vel" => self.axis(T::Velocity)?,
            // X and Y alone: see `ScreenAxis`.
            "screenpos" => self.screen_axis(T::ScreenPosition)?,
            "camerapos" => self.screen_axis(T::CameraPosition)?,
            "p2dist" => self.axis(T::OpponentDistance)?,
            "p2bodydist" => self.axis(T::OpponentBodyDistance)?,
            "parentdist" => self.axis(T::ParentDistance)?,
            "rootdist" => self.axis(T::RootDistance)?,
            "hitvel" => self.axis(T::HitVelocity)?,

            "var" => self.read_with_one_argument(T::Variable)?,
            "fvar" => self.read_with_one_argument(T::FloatVariable)?,
            "sysvar" => self.read_with_one_argument(T::SystemVariable)?,
            "sysfvar" => self.read_with_one_argument(T::SystemFloatVariable)?,
            "animelemno" => self.read_with_one_argument(T::AnimationElementNumber)?,
            "animelemtime" => self.read_with_one_argument(T::AnimationElementTime)?,
            "animexist" => self.read_with_one_argument(T::AnimationExists)?,
            "selfanimexist" => self.read_with_one_argument(T::SelfAnimationExists)?,
            "numprojid" => self.read_with_one_argument(T::ProjectileCountById)?,
            "playeridexist" => self.read_with_one_argument(T::PlayerIdExists)?,
            "projcanceltime" => self.read_with_one_argument(T::ProjectileCancelTime)?,
            "projcontacttime" => self.read_with_one_argument(T::ProjectileContactTime(ProjectileContact::Either))?,
            "projguardedtime" => self.read_with_one_argument(T::ProjectileContactTime(ProjectileContact::Guarded))?,
            "projhittime" => self.read_with_one_argument(T::ProjectileContactTime(ProjectileContact::Hit))?,
            "const240p" => self.read_with_one_argument(T::Const240p)?,
            "const480p" => self.read_with_one_argument(T::Const480p)?,
            "const720p" => self.read_with_one_argument(T::Const720p)?,

            "numexplod" => self.read_with_argument_or(T::ExplodCount, EVERY_ONE)?,
            "numhelper" => self.read_with_optional_argument(T::HelperCount)?,
            "numtarget" => self.read_with_argument_or(T::TargetCount, EVERY_ONE)?,
            // With an ID, a helper with that one, 0 included; without, any helper.
            "ishelper" if self.tokenizer.peek() == Some(b'(') => self.read_with_one_argument(T::IsHelperWithId)?,
            "ishelper" => plain(T::IsHelper),

            "abs" => self.math(MathFunction::Absolute, 1)?,
            "acos" => self.math(MathFunction::ArcCosine, 1)?,
            "asin" => self.math(MathFunction::ArcSine, 1)?,
            "atan" => self.math(MathFunction::ArcTangent, 1)?,
            "ceil" => self.math(MathFunction::Ceiling, 1)?,
            "cos" => self.math(MathFunction::Cosine, 1)?,
            "exp" => self.math(MathFunction::Exponential, 1)?,
            "floor" => self.math(MathFunction::Floor, 1)?,
            "ln" => self.math(MathFunction::NaturalLog, 1)?,
            "log" => self.math(MathFunction::Log, 2)?,
            "sin" => self.math(MathFunction::Sine, 1)?,
            "tan" => self.math(MathFunction::Tangent, 1)?,

            "ifelse" => {
                let [condition, when_true, when_false] = self.three_arguments()?;
                Node::IfElse {
                    condition,
                    when_true,
                    when_false,
                }
            }
            "cond" => {
                let [condition, when_true, when_false] = self.three_arguments()?;
                Node::Cond {
                    condition,
                    when_true,
                    when_false,
                }
            }

            "animelem" => self.animation_element()?,
            "timemod" => self.time_modulo()?,
            "statetype" => self.state_type(false)?,
            "p2statetype" => self.state_type(true)?,
            "movetype" => self.move_type(false)?,
            "p2movetype" => self.move_type(true)?,
            "command" => self.command()?,
            "name" | "p1name" => self.name_compare(NameOwner::Player)?,
            "p2name" => self.name_compare(NameOwner::Opponent)?,
            "p3name" => self.name_compare(NameOwner::Partner)?,
            "p4name" => self.name_compare(NameOwner::OpponentPartner)?,
            "authorname" => self.name_compare(NameOwner::Author)?,
            "teammode" => self.team_mode()?,
            "const" => self.const_read()?,
            "gethitvar" => self.hit_variable()?,
            "stagevar" => self.stage_variable()?,
            "hitdefattr" => self.hit_definition_attribute()?,

            // `ProjHit1234`, whose id is stuck to its name.
            other => {
                let projectile = [
                    ("projhit", ProjectileContact::Hit),
                    ("projguarded", ProjectileContact::Guarded),
                    ("projcontact", ProjectileContact::Either),
                ]
                .into_iter()
                .find_map(|(prefix, contact)| Some((contact, other.strip_prefix(prefix)?)))
                .filter(|(_, digits)| digits.bytes().all(|byte| byte.is_ascii_digit()));
                match projectile {
                    Some((contact, digits)) => self.projectile(contact, digits)?,
                    None => return Ok(None),
                }
            }
        }))
    }

    /// One letter for a part: `Vel X`, or `Z`, see [`Axis`]. Nothing may be stuck to it.
    fn axis(&mut self, trigger: fn(Axis) -> Trigger) -> Result<Node, ExpressionError> {
        let word = self.tokenizer.read_word();
        let axis = match word {
            "x" | "X" => Axis::X,
            "y" | "Y" => Axis::Y,
            "z" | "Z" => Axis::Z,
            _ => return Err(self.tokenizer.error("expected x, y or z")),
        };
        Ok(plain(trigger(axis)))
    }

    /// One letter for a part of the screen: `ScreenPos X`, see [`ScreenAxis`].
    fn screen_axis(&mut self, trigger: fn(ScreenAxis) -> Trigger) -> Result<Node, ExpressionError> {
        let word = self.tokenizer.read_word();
        let axis = match word {
            "x" | "X" => ScreenAxis::X,
            "y" | "Y" => ScreenAxis::Y,
            _ => return Err(self.tokenizer.error("expected x or y")),
        };
        Ok(plain(trigger(axis)))
    }

    fn read_with_one_argument(&mut self, trigger: Trigger) -> Result<Node, ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let argument = self.expression(precedence::LOWEST)?;
        self.tokenizer.expect(b')')?;
        Ok(Node::Read {
            trigger,
            arguments: vec![argument],
        })
    }

    fn read_with_optional_argument(&mut self, trigger: Trigger) -> Result<Node, ExpressionError> {
        if self.tokenizer.peek() == Some(b'(') {
            self.read_with_one_argument(trigger)
        } else {
            Ok(plain(trigger))
        }
    }

    /// A trigger whose argument is `default` when none is written.
    fn read_with_argument_or(&mut self, trigger: Trigger, default: i32) -> Result<Node, ExpressionError> {
        if self.tokenizer.peek() == Some(b'(') {
            self.read_with_one_argument(trigger)
        } else {
            Ok(Node::Read {
                trigger,
                arguments: vec![Node::Int(default)],
            })
        }
    }

    fn math(&mut self, function: MathFunction, count: usize) -> Result<Node, ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let mut arguments = Vec::with_capacity(count);
        for index in 0..count {
            if index > 0 {
                self.tokenizer.expect(b',')?;
            }
            arguments.push(self.expression(precedence::LOWEST)?);
        }
        self.tokenizer.expect(b')')?;
        Ok(Node::Math { function, arguments })
    }

    fn three_arguments(&mut self) -> Result<[Box<Node>; 3], ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let first = self.expression(precedence::LOWEST)?;
        self.tokenizer.expect(b',')?;
        let second = self.expression(precedence::LOWEST)?;
        self.tokenizer.expect(b',')?;
        let third = self.expression(precedence::LOWEST)?;
        self.tokenizer.expect(b')')?;
        Ok([Box::new(first), Box::new(second), Box::new(third)])
    }

    /// The second part of an old-style trigger, as [`comparison_after`](Self::comparison_after)
    /// reads it. If what comes next isn't one, it is left alone, comma included. `required` is
    /// for a trigger that can't do without it, `TimeMod`.
    fn clause_comparison(&mut self, required: bool) -> Result<Option<IntegerRange>, ExpressionError> {
        let start = self.tokenizer.position;
        let had_comma = self.tokenizer.accept(b',');
        let found = self.comparison_after(had_comma || !required)?;
        if found.is_none() {
            self.tokenizer.position = start;
        }
        Ok(found)
    }

    /// The second part of `AnimElem` and the projectile triggers, which can be left out, for
    /// `= 0`. A comma followed by nothing a value starts with is an empty second part:
    /// `AnimElem = 2,` and `AnimElem = 2, && x` are `AnimElem = 2`.
    fn optional_clause(&mut self) -> Result<IntegerRange, ExpressionError> {
        if let Some(range) = self.clause_comparison(false)? {
            return Ok(range);
        }
        let start = self.tokenizer.position;
        let empty = self.tokenizer.accept(b',')
            && (matches!(self.tokenizer.peek(), None | Some(b')' | b']')) || self.tokenizer.peek_infix().is_some());
        if !empty {
            self.tokenizer.position = start;
        }
        Ok(IntegerRange::equal(0))
    }

    /// The comparison of an old-style trigger's second part, read from where the tokenizer is;
    /// `None` when what comes next isn't one. Follows Ikemen-GO:
    ///
    /// - `<`, `>`, `<=` and `>=` take a number, which may come after stray text (see
    ///   [`skip_to_the_number`](Self::skip_to_the_number)). The comma before them is optional.
    /// - `=` and `!=` take a number or an interval, the same way.
    /// - With no operator, a number (`-` included) or an interval is compared with `=`, when
    ///   `bare_allowed`: after a comma, or anywhere for a trigger whose second part can be left
    ///   out. `TimeMod = 4 2` doesn't load, and `AnimElem = 2 3` is `AnimElem = 2, = 3`.
    /// - Anything else is no second part, and is left for what reads on.
    fn comparison_after(&mut self, bare_allowed: bool) -> Result<Option<IntegerRange>, ExpressionError> {
        let first = self.tokenizer.peek();
        let second = self.tokenizer.peek_second();
        let ordering: Option<(RangeFromBound, usize)> = match (first, second) {
            (Some(b'<'), Some(b'=')) => Some((IntegerRange::less_or_equal, 2)),
            (Some(b'<'), _) => Some((IntegerRange::less, 1)),
            (Some(b'>'), Some(b'=')) => Some((IntegerRange::greater_or_equal, 2)),
            (Some(b'>'), _) => Some((IntegerRange::greater, 1)),
            _ => None,
        };
        if let Some((range, length)) = ordering {
            self.tokenizer.position += length;
            self.skip_to_the_number(false)?;
            return Ok(Some(range(self.tokenizer.read_int_after_one_minus()?)));
        }
        let equality = match (first, second) {
            (Some(b'='), _) => Some((false, 1)),
            (Some(b'!'), Some(b'=')) => Some((true, 2)),
            _ => None,
        };
        if let Some((negated, length)) = equality {
            self.tokenizer.position += length;
            self.skip_to_the_number(true)?;
            let range = self.number_or_interval()?;
            return Ok(Some(if negated { range.negated() } else { range }));
        }
        if bare_allowed && self.bare_value_follows() {
            return self.number_or_interval().map(Some);
        }
        Ok(None)
    }

    /// Whether a number with no operator before it, or an interval, comes next.
    fn bare_value_follows(&mut self) -> bool {
        match self.tokenizer.peek() {
            Some(b'0'..=b'9' | b'[' | b'(') => true,
            Some(b'-') => {
                let after_sign = self.tokenizer.position + 1;
                let start = self.tokenizer.position;
                self.tokenizer.position = after_sign;
                let digit_follows = matches!(self.tokenizer.peek(), Some(b'0'..=b'9'));
                self.tokenizer.position = start;
                digit_follows
            }
            _ => false,
        }
    }

    /// The number, or interval, of an old-style trigger's second part, as an `=` compares it.
    fn number_or_interval(&mut self) -> Result<IntegerRange, ExpressionError> {
        match self.tokenizer.peek() {
            Some(b'[' | b'(') => self.clause_interval(),
            _ => Ok(IntegerRange::equal(self.tokenizer.read_int_after_one_minus()?)),
        }
    }

    /// Moves to the number after an old-style trigger's operator, or to an interval when
    /// `interval_too`, past whatever comes before it: `>= +4` is
    /// `>= 4`, and `AnimElem = 2 = || AnimElem = 4` is `AnimElem = 2, = 4`, not an or. It stops at
    /// the first `-`, which is the number's sign.
    fn skip_to_the_number(&mut self, interval_too: bool) -> Result<(), ExpressionError> {
        let starts = |byte: u8| byte.is_ascii_digit() || byte == b'-' || interval_too && matches!(byte, b'[' | b'(');
        if self.tokenizer.skip_until(starts) {
            Ok(())
        } else {
            Err(self.tokenizer.error("expected a number"))
        }
    }

    /// `[1, 3)` with fixed numbers, in an old-style trigger, from its opening bracket. Follows
    /// Ikemen-GO: each bound may have signs before it (`[ +1,+3 ]`), and whatever stands between
    /// a bound and the comma after it, or the second bound and the closing bracket, is passed
    /// over: `[1 x, 3 y]` is `[1, 3]`.
    fn clause_interval(&mut self) -> Result<IntegerRange, ExpressionError> {
        let low_open = match self.tokenizer.peek() {
            Some(b'[') => false,
            Some(b'(') => true,
            _ => return Err(self.tokenizer.error("expected '[' or '('")),
        };
        self.tokenizer.position += 1;
        let low = self.tokenizer.read_signed_int()?;
        if !self.tokenizer.skip_until(|byte| byte == b',') {
            return Err(self.tokenizer.error("expected ','"));
        }
        self.tokenizer.position += 1;
        let high = self.tokenizer.read_signed_int()?;
        if !self.tokenizer.skip_until(|byte| matches!(byte, b']' | b')')) {
            return Err(self.tokenizer.error("expected the end of an interval"));
        }
        let high_open = self.tokenizer.peek() == Some(b')');
        self.tokenizer.position += 1;
        Ok(IntegerRange::interval(low, high, low_open, high_open))
    }

    /// `AnimElem = n` or `AnimElem = n, [operator] time`. The operator before `n` is ignored.
    fn animation_element(&mut self) -> Result<Node, ExpressionError> {
        self.tokenizer.skip_to_equals()?;
        let element = self.tokenizer.read_digits()?;
        if element == 0 {
            return Err(self.tokenizer.error("an animation's elements start at 1"));
        }
        let time = self.optional_clause()?;
        Ok(plain(Trigger::AnimationElement { element, time }))
    }

    /// `TimeMod = divisor, remainder`, with the second part needed. The docs say an operator
    /// before the divisor compares the remainder. Follows Ikemen-GO: any with an `=` in it reads as
    /// `=`, one without is refused, and an operator after the comma is read.
    fn time_modulo(&mut self) -> Result<Node, ExpressionError> {
        self.tokenizer.skip_to_equals()?;
        let divisor = self.tokenizer.read_digits()?;
        if divisor == 0 {
            return Err(self.tokenizer.error("TimeMod can't divide by 0"));
        }
        let Some(remainder) = self.clause_comparison(true)? else {
            return Err(self.tokenizer.error("TimeMod needs a remainder"));
        };
        Ok(plain(Trigger::TimeModulo { divisor, remainder }))
    }

    /// `ProjHit1234 = 1` or `ProjHit1234 = 1, >= 2`, whose id is stuck to its name.
    fn projectile(&mut self, contact: ProjectileContact, digits: &str) -> Result<Node, ExpressionError> {
        let id = if digits.is_empty() {
            0
        } else {
            digits
                .parse::<i32>()
                .map_err(|_| self.tokenizer.error(format!("invalid trigger: {digits}")))?
        };
        self.tokenizer.skip_to_equals()?;
        let expected = self.tokenizer.read_digits()? != 0;
        let time = self.optional_clause()?;
        Ok(plain(Trigger::ProjectileContact {
            contact,
            id,
            expected,
            time,
        }))
    }

    /// The first letter of a word, which is all that counts of it: `stand` is `S`. Follows
    /// Ikemen-GO.
    fn letter(&mut self) -> Result<u8, ExpressionError> {
        let word = self.tokenizer.read_word();
        match word.as_bytes() {
            [letter, ..] => Ok(letter.to_ascii_lowercase()),
            [] => Err(self.tokenizer.error("expected a letter")),
        }
    }

    /// The `=` or `!=` after `StateType`, `MoveType` and `TeamMode`, and whether it is `!=`.
    /// Follows Ikemen-GO and the docs: no other operator is read.
    fn equal_or_not(&mut self) -> Result<bool, ExpressionError> {
        match (self.tokenizer.peek(), self.tokenizer.peek_second()) {
            (Some(b'='), _) => {
                self.tokenizer.position += 1;
                Ok(false)
            }
            (Some(b'!'), Some(b'=')) => {
                self.tokenizer.position += 2;
                Ok(true)
            }
            _ => Err(self.tokenizer.error("expected '=' or '!='")),
        }
    }

    fn state_type(&mut self, of_opponent: bool) -> Result<Node, ExpressionError> {
        let negated = self.equal_or_not()?;
        let value = match self.letter()? {
            b's' => StateType::Standing,
            b'c' => StateType::Crouching,
            b'a' => StateType::Air,
            b'l' => StateType::LyingDown,
            _ => return Err(self.tokenizer.error("a state type is S, C, A or L")),
        };
        Ok(plain(if of_opponent {
            Trigger::OpponentStateType { value, negated }
        } else {
            Trigger::StateType { value, negated }
        }))
    }

    fn move_type(&mut self, of_opponent: bool) -> Result<Node, ExpressionError> {
        let negated = self.equal_or_not()?;
        let value = match self.letter()? {
            b'a' => MoveType::Attack,
            b'i' => MoveType::Idle,
            b'h' => MoveType::BeingHit,
            _ => return Err(self.tokenizer.error("a move type is A, I or H")),
        };
        Ok(plain(if of_opponent {
            Trigger::OpponentMoveType { value, negated }
        } else {
            Trigger::MoveType { value, negated }
        }))
    }

    fn command(&mut self) -> Result<Node, ExpressionError> {
        let negated = self.tokenizer.skip_to_equals()?;
        self.tokenizer.skip_spaces();
        let name = self.tokenizer.read_string()?;
        let index = self
            .names
            .command(name)
            .ok_or_else(|| self.tokenizer.error(format!("undefined command: {name}")))?;
        Ok(plain(Trigger::Command { index, negated }))
    }

    /// The operator of a `Name`, `P2Name` (and the like) or `StageVar` comparison: true for
    /// `!=`. Only `=` and `!=` are read, as the docs say ("other operators not valid"), and
    /// nothing may stand before them: `Name >= "x"` and `Name x = "x"` don't load. Ikemen-GO
    /// reads a name as a text value that any operator takes, as one of its own extras, and has
    /// no skipping to an `=` either.
    fn name_operator(&mut self) -> Result<bool, ExpressionError> {
        self.equal_or_not()
    }

    fn name_compare(&mut self, owner: NameOwner) -> Result<Node, ExpressionError> {
        let negated = self.name_operator()?;
        self.tokenizer.skip_spaces();
        let name = self.tokenizer.read_string()?;
        let text = self.names.text(name);
        Ok(plain(Trigger::Name { owner, text, negated }))
    }

    fn team_mode(&mut self) -> Result<Node, ExpressionError> {
        let negated = self.equal_or_not()?;
        let word = self.tokenizer.read_word().to_ascii_lowercase();
        let value = match word.as_str() {
            "single" => TeamMode::Single,
            "simul" => TeamMode::Simultaneous,
            "turns" => TeamMode::Turns,
            _ => return Err(self.tokenizer.error("a team mode is single, simul or turns")),
        };
        Ok(plain(Trigger::TeamMode { value, negated }))
    }

    fn const_read(&mut self) -> Result<Node, ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let key = self.tokenizer.read_key();
        let key = ConstKey::from_name(key).ok_or_else(|| self.tokenizer.error(format!("invalid const: {key}")))?;
        self.tokenizer.expect(b')')?;
        Ok(plain(Trigger::Const(key)))
    }

    fn hit_variable(&mut self) -> Result<Node, ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let key = self.tokenizer.read_key().to_ascii_lowercase();
        let key =
            HitVarKey::from_name(&key).ok_or_else(|| self.tokenizer.error(format!("invalid gethitvar: {key}")))?;
        self.tokenizer.expect(b')')?;
        Ok(plain(Trigger::HitVariable(key)))
    }

    fn stage_variable(&mut self) -> Result<Node, ExpressionError> {
        self.tokenizer.expect(b'(')?;
        let key = self.tokenizer.read_key().to_ascii_lowercase();
        let key = match key.as_str() {
            "info.name" => StageKey::Name,
            "info.displayname" => StageKey::DisplayName,
            "info.author" | "info.authorname" => StageKey::Author,
            _ => return Err(self.tokenizer.error(format!("invalid stagevar: {key}"))),
        };
        self.tokenizer.expect(b')')?;
        let negated = self.name_operator()?;
        self.tokenizer.skip_spaces();
        let text = self.tokenizer.read_string()?;
        let text = self.names.text(text);
        Ok(plain(Trigger::StageVariable { key, text, negated }))
    }

    /// `HitDefAttr = SCA, NA, HP`. The list ends at the first thing that isn't a kind, which
    /// is left alone.
    fn hit_definition_attribute(&mut self) -> Result<Node, ExpressionError> {
        let negated = self.tokenizer.skip_to_equals()?;
        let word = self.tokenizer.read_word().to_ascii_lowercase();
        let mut attributes = HitAttributes::default();
        for letter in word.bytes() {
            attributes.states |= match letter {
                b's' => HitAttributes::STANDING,
                b'c' => HitAttributes::CROUCHING,
                b'a' => HitAttributes::AIR,
                _ => return Err(self.tokenizer.error("an attack's state is S, C or A")),
            };
        }
        loop {
            let before_comma = self.tokenizer.position;
            if !self.tokenizer.accept(b',') {
                break;
            }
            let word = self.tokenizer.read_word().to_ascii_lowercase();
            match HitAttributes::kinds_named(&word) {
                Some(kinds) => attributes.kinds |= kinds,
                None => {
                    self.tokenizer.position = before_comma;
                    break;
                }
            }
        }
        Ok(plain(Trigger::HitDefinitionAttribute { attributes, negated }))
    }
}

/// Whether `word`, in any case, names something an expression reads: a trigger (`time`,
/// `var`), a function (`abs`, `ifelse`), a constant (`pi`) or a redirection (`parent`).
pub fn is_trigger_name(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    if redirection_named(&word).is_some() {
        return true;
    }
    let mut names = Names::default();
    let mut builder = TreeBuilder::new("", &mut names);
    // A name that is known but isn't followed by what it needs, here nothing, is still known.
    !matches!(builder.known_trigger(&word), Ok(None))
}

fn plain(trigger: Trigger) -> Node {
    Node::Read {
        trigger,
        arguments: Vec::new(),
    }
}

fn binding_of(infix: Infix) -> u8 {
    use BinaryOperator as Binary;
    match infix {
        Infix::Assign => precedence::ASSIGN,
        Infix::Binary(operator) => match operator {
            Binary::LogicalOr => precedence::LOGICAL_OR,
            Binary::LogicalXor => precedence::LOGICAL_XOR,
            Binary::LogicalAnd => precedence::LOGICAL_AND,
            Binary::BitOr => precedence::BIT_OR,
            Binary::BitXor => precedence::BIT_XOR,
            Binary::BitAnd => precedence::BIT_AND,
            Binary::Equal | Binary::NotEqual => precedence::EQUALITY,
            Binary::Greater | Binary::GreaterOrEqual | Binary::Less | Binary::LessOrEqual => precedence::ORDER,
            Binary::Add | Binary::Subtract => precedence::ADD,
            Binary::Multiply | Binary::Divide | Binary::Modulo => precedence::MULTIPLY,
            Binary::Power => precedence::POWER,
        },
    }
}

fn redirection_named(word: &str) -> Option<Redirection> {
    Some(match word {
        "parent" => Redirection::Parent,
        "root" => Redirection::Root,
        "helper" => Redirection::Helper,
        "target" => Redirection::Target,
        "partner" => Redirection::Partner,
        "enemy" => Redirection::Enemy,
        "enemynear" => Redirection::EnemyNear,
        "playerid" => Redirection::PlayerId,
        _ => return None,
    })
}
