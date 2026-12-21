//! Operators, precedence and irregular syntax give what M.U.G.E.N 1.1 documents, through every
//! way an expression can run.

mod support;

use mugen_expressions::cell::{FIRST_VARIABLE, STANDBY, STATE_NUMBER, TIME};
use mugen_expressions::Value::{self, Bottom, Float, Int};
use mugen_expressions::{BinaryOperator, Node, UnaryOperator};
use support::*;

fn check(text: &str, expected: Value) {
    let mut names = names();
    let tree = tree_evaluator::evaluate(&parse_into(text, &mut names), names.texts(), &mut fight(), 0);
    assert!(
        same(tree, expected),
        "{text}: the tree gives {tree:?}, not {expected:?}"
    );
    let bytecode = by_bytecode(text, &mut fight());
    assert!(
        same(bytecode, expected),
        "{text}: bytecode gives {bytecode:?}, not {expected:?}"
    );
    assert_eq!(by_steps(text, &mut fight()), expected.is_true(), "{text}: as a trigger");
}

#[test]
fn numbers_read_as_written() {
    check("7", Int(7));
    check("7.0", Float(7.0));
    check(".5", Float(0.5));
    check("1.", Float(1.0));
    check("-.5", Float(-0.5));
    check("1.5e3", Float(1500.0));
    check("1.e2", Float(100.0));
    check("1.5E+3", Float(1500.0));
    check("99999999999", Int(i32::MAX));
    check("-2147483648", Int(i32::MIN));
}

#[test]
fn a_minus_is_a_sign_only_where_a_value_is_expected() {
    check("3-2", Int(1));
    check("3 -2", Int(1));
    check("3- 2", Int(1));
    check("3--2", Int(5));
    check("3 - -2", Int(5));
    check("- 5", Int(-5));
}

#[test]
fn precedence_is_as_documented() {
    check("3+2*5", Int(13));
    check("(3+2)*5", Int(25));
    check("5.0*5/6", Float(5.0 * 5.0 / 6.0));
    check("5/6*5.0", Float(0.0));
    check("-!0", Int(-1));
    // The docs walk through this one and get 1, by saying that `0 < 1` is 0. By their own rules
    // it is 1, which makes this 0.
    check("1.0 = (2 = (1 > 0) + !(0 < 1))", Int(0));
    check("-2**2", Int(4));
    check("- 2 ** 2", Int(4));
    check("2**3**2", Int(64));
    check("1 < 2 < 3", Int(1));
    check("3 > 2 > 1", Int(0));
    check("1 = 1 = 1", Int(1));
    check("1 + 2 = 3", Int(1));
    check("1 | 2 = 2", Int(1));
    check("5 & 1 = 1", Int(1));
    check("1 ^^ 1 || 1", Int(1));
    check("1 && 0 ^^ 1", Int(1));
}

#[test]
fn a_not_written_after_a_value_is_the_not_of_that_value() {
    check("time !", Int(1));
    check("(time!)", Int(1));
    check("1 !", Int(0));
    check("(1 ! !)", Int(1));
    check("!time !", Int(0));
    check("ifelse(time !, 5, 6)", Int(5));
    // It applies to the value with what is written before it, as in Ikemen-GO.
    check("-time !", Int(1));
    check("-time ! !", Int(0));
    check("~time !", Int(0));
    check("-(time !)", Int(-1));
    check("(-time) !", Int(1));
    check("-1 !", Int(0));
    check("time > 5 !", Int(0));
    check("2 * time !", Int(2));
    // A number's sign is part of it.
    check("-0 !", Int(1));
    // `!=` is still not-equal.
    check("time != 1", Int(1));
    check("time !=1", Int(1));
}

/// Ikemen-GO runs these, giving the same as here.
#[test]
fn an_operator_can_follow_a_not_written_after_a_value() {
    check("time ! && 1", Int(1));
    check("time ! = 1", Int(1));
    check("time ! + 1", Int(2));
    check("2 * time ! + 1", Int(3));
    check("time ! -1", Int(0));
    check("time !!= 1", Int(0));
    check("0 ! || 0", Int(1));
}

#[test]
fn a_not_written_after_a_value_wraps_it_alone() {
    let not = |operand: Node| Node::Unary {
        operator: UnaryOperator::LogicalNot,
        operand: Box::new(operand),
    };
    let time = || parse("time");
    assert_eq!(parse("time !"), not(time()));
    assert_eq!(parse("time ! !"), not(not(time())));
    let negate = |operand: Node| Node::Unary {
        operator: UnaryOperator::Negate,
        operand: Box::new(operand),
    };
    assert_eq!(parse("-time !"), not(negate(time())));
    assert_eq!(parse("- -time !"), not(negate(negate(time()))));
    assert_eq!(parse("!time !"), not(not(time())));
    assert_eq!(parse("-1 !"), not(Node::Int(-1)));
    assert_eq!(
        parse("time > 5 !"),
        Node::Binary {
            operator: BinaryOperator::Greater,
            left: Box::new(time()),
            right: Box::new(not(Node::Int(5))),
        }
    );
}

#[test]
fn arithmetic_keeps_or_promotes_types() {
    check("7/2", Int(3));
    check("7.0/2", Float(3.5));
    check("-7/2", Int(-3));
    check("7%3", Int(1));
    check("-7%3", Int(-1));
    check("7%-3", Int(1));
    check("1 = 1.0", Int(1));
    check("16777217 = 16777216.0", Int(1));
    check("2147483647 + 1", Int(i32::MIN));
    check("(-2147483647 - 1) / -1", Int(i32::MIN));
    check("(-2147483647 - 1) % -1", Int(0));
}

#[test]
fn powers_clamp_and_promote() {
    check("2**3", Int(8));
    check("2**30", Int(1073741824));
    check("2**31", Int(i32::MAX));
    check("(-2)**31", Int(i32::MIN));
    // Past the bottom of the int range, which only a negative base reaches, as for the top.
    check("(-3)**21", Int(i32::MIN));
    check("(-2)**33", Int(i32::MIN));
    check("(-2)**3", Int(-8));
    check("0**0", Int(1));
    check("2**-1", Float(0.5));
    check("2.0**2", Float(4.0));
    check("2**0.5", Float(std::f64::consts::SQRT_2 as f32));
    check("(-1)**.5", Bottom);
    check("0**-1", Float(f32::INFINITY));
}

#[test]
fn intervals_take_their_ends_as_written() {
    check("(1 = [0,2]) = (0,1)", Int(0));
    check("3 = [1,3]", Int(1));
    check("3 = [1,3)", Int(0));
    check("1 = (1,3)", Int(0));
    check("1 != (1,3)", Int(1));
    check("2 != [1,3]", Int(0));
    check("2.5 = [2,3]", Int(1));
    check("1 = (1,2)", Int(0));
    check("1 != (1,2)", Int(1));
    check("time = [0,0]", Int(1));
    check("time != (0,1)", Int(1));
}

#[test]
fn bottom_counts_as_zero_for_operators() {
    check("1/0", Bottom);
    check("(1/0)+5", Int(5));
    check("(1/0)*5", Int(0));
    check("(1/0)=0", Int(1));
    check("(1/0)<5", Int(1));
    check("(1/0)>5", Int(0));
    // The not of bottom stays bottom, which a trigger takes as false.
    check("!(1/0)", Bottom);
    check("!!(1/0)", Bottom);
    check("-(1/0)", Int(0));
    check("(1/0)&&1", Int(0));
    check("(1/0)||1", Int(1));
    check("5.0/0", Bottom);
    check("5%0", Bottom);
    check("5%2.0", Bottom);
    check("1.0&1", Bottom);
    check("~1.0", Bottom);
}

#[test]
fn bottom_stays_bottom_where_it_is_tested() {
    check("(1/0)=[0,5]", Bottom);
    check("(1/0)!=[0,5]", Bottom);
    check("abs(1/0)", Bottom);
    check("floor(1/0)", Bottom);
    check("var(1/0)", Bottom);
    check("var(60)", Bottom);
    check("var(-1)", Bottom);
    check("fvar(40)", Bottom);
    check("sysvar(5)", Bottom);
    check("ln(0)", Bottom);
    check("log(1,1)", Bottom);
    check("asin(2)", Bottom);
    check("acos(-2)", Bottom);
}

#[test]
fn a_bound_of_bottom_gives_bottom() {
    check("3 = [1/0, 5]", Bottom);
    check("3 = [0, 1/0]", Bottom);
    check("3 != [1/0, 5]", Bottom);
    check("3 = (1/0, 5)", Bottom);
    check("time = [0, var(60)]", Bottom);
    check("time != [var(60), 5]", Bottom);
}

/// When any of the three is a float, all three compare as floats, as the docs say.
#[test]
fn an_interval_with_a_float_compares_all_of_it_as_floats() {
    // 16777217 is 16777216 as a float, which an int comparison with the high end wouldn't let in.
    check("16777217 = [16777216.0, 16777216]", Int(1));
    check("16777217 = [16777216, 16777216]", Int(0));
    check("2 = [1.5, 2]", Int(1));
    check("2 = [1.5, 2)", Int(0));
}

#[test]
fn a_logarithm_in_base_1_divides_by_0() {
    check("log(1,5)", Float(f32::INFINITY));
    check("log(1,0.5)", Float(f32::NEG_INFINITY));
}

#[test]
fn math_works_on_an_int_as_it_is() {
    // As 32-bit floats, both would be 16777216.
    check("sin(16777217) = sin(16777216)", Int(0));
    check("floor(16777217)", Int(16777217));
}

#[test]
fn floor_and_ceil_give_the_int_at_the_end_of_the_range_past_it() {
    check("floor(-2.5)", Int(-3));
    check("ceil(-2.5)", Int(-2));
    check("floor(2147483648.0)", Int(i32::MAX));
    check("floor(-2147483648.0)", Int(i32::MIN));
    check("ceil(1.e10)", Int(i32::MAX));
    check("ceil(-1.e10)", Int(i32::MIN));
    check("floor(1.e38 * 10)", Int(i32::MAX));
    check("ceil(-1.e38 * 10)", Int(i32::MIN));
}

#[test]
fn a_float_that_is_not_a_number_is_bottom() {
    check("1.e38 * 1.e38 - 1.e38 * 1.e38", Bottom);
    check("(1.e38 * 10) / (1.e38 * 10)", Bottom);
    check("(1.e38 * 10) * 0", Bottom);
    check("sin(1.e38 * 10)", Bottom);
    check("1.e38 * 10", Float(f32::INFINITY));
}

#[test]
fn a_failed_redirection_gives_bottom_and_operators_count_it_as_zero() {
    // Nobody has a partner in the made-up fight.
    check("partner,time", Bottom);
    check("partner,time < 5", Int(1));
    check("partner,time > 5", Int(0));
    check("partner,statetype = A", Bottom);
    check("partner,statetype != A", Bottom);
    // The not of bottom stays bottom, but a comparison has counted it as 0 already.
    check("!(partner,statetype = A)", Bottom);
    check("!(partner,statetype != A)", Bottom);
    check("!(partner,time < 5)", Int(0));
    check("!(partner,time > 5)", Int(1));
    check("partner,time = [0,5]", Bottom);
    check("partner,time != [0,5]", Bottom);
    check("partner,var(0) = 0", Int(1));
    check("partner,cond(1,1,1)", Bottom);
    check("partner,ifelse(1,1,1)", Bottom);
}

/// What `&&` and `||` leave out when their left side settles them can't be seen: it assigns
/// nothing and asks `Random` for nothing. Through every way an expression runs.
#[test]
fn and_or_stop_as_soon_as_the_left_side_settles() {
    let written = |text: &str| {
        let mut by_tree = fight();
        let mut names = names();
        let node = parse_into(text, &mut names);
        tree_evaluator::evaluate(&node, names.texts(), &mut by_tree, 0);
        let mut by_machine = fight();
        by_bytecode(text, &mut by_machine);
        let mut stepped = fight();
        by_steps(text, &mut stepped);
        let variable = |own: &simulated_fight::SimulatedFight| own.players[0].cells[FIRST_VARIABLE];
        assert_eq!(variable(&by_tree), variable(&by_machine), "{text}");
        assert_eq!(variable(&by_tree), variable(&stepped), "{text}");
        variable(&by_tree)
    };
    assert_eq!(written("0 && var(0) := 1"), 0);
    assert_eq!(written("1 || var(0) := 1"), 0);
    assert_eq!(written("1 && var(0) := 2"), 2);
    assert_eq!(written("0 || var(0) := 3"), 3);
    assert_eq!(written("(1/0) && var(0) := 4"), 0, "bottom is false");
    assert_eq!(written("ctrl && var(0) := 5"), 0);
    assert_eq!(written("!ctrl && var(0) := 6"), 6);
    assert_eq!(written("(0 && var(0) := 7) || var(0) := 8"), 8);
    assert_eq!(written("ifelse(1 || var(0) := 9, 1, 2)"), 0);
    let asks_random = |text: &str| {
        let mut own = fight();
        let before = own.random_seed;
        by_bytecode(text, &mut own);
        let mut stepped = fight();
        by_steps(text, &mut stepped);
        assert_eq!(own.random_seed, stepped.random_seed, "{text}");
        own.random_seed != before
    };
    assert!(!asks_random("0 && random"));
    assert!(!asks_random("1 || random"));
    assert!(asks_random("1 && random"));
    assert!(asks_random("0 || random"));
    // They give 1 or 0, whatever their sides come to.
    check("2 && 3", Int(1));
    check("0 || 2.5", Int(1));
    check("time || 0.0", Int(0));
}

/// `StandBy` reads 0 where nothing puts a player on standby, and bottom with no one to read.
#[test]
fn standby_reads_0_unless_a_fight_sets_it() {
    check("standby", Int(0));
    check("!standby", Int(1));
    check("partner, standby", Bottom);
    let mut own = fight();
    own.players[0].cells[STANDBY] = 1;
    assert!(by_steps("standby", &mut own));
}

/// A redirection's argument written as a float is cut toward zero when it runs, as Ikemen-GO does.
#[test]
fn a_redirections_float_argument_is_cut_toward_zero() {
    // The made-up fight's first player has the ID 56.
    check("playerid(56.9), id", Int(56));
    check("playerid(55.9), id", Bottom);
    check("playerid(112 / 2.0), id", Int(56));
}

#[test]
fn if_else_runs_all_of_it_and_cond_only_what_it_chooses() {
    check("ifelse(1, 2, 3)", Int(2));
    check("ifelse(0, 1.5, 2)", Int(2));
    check("ifelse(1, 1.5, 2)", Float(1.5));
    check("ifelse(0, 1/0, 2)", Int(2));
    check("ifelse(1, 1/0, 2)", Bottom);
    check("ifelse(1/0, 1, 2)", Int(2));
    check("cond(1, 2, 3)", Int(2));
    check("cond(0, 1/0, 2)", Int(2));
    check("cond(1/0, 1, 2)", Bottom);
    let mut own = fight();
    assert_eq!(by_bytecode("ifelse(0, var(0) := 1, 2)", &mut own), Int(2));
    assert_eq!(own.players[0].cells[FIRST_VARIABLE], 1);
    let mut own = fight();
    assert_eq!(by_bytecode("cond(0, var(0) := 1, 2)", &mut own), Int(2));
    assert_eq!(own.players[0].cells[FIRST_VARIABLE], 0);
}

#[test]
fn assignments_write_and_give_what_was_written() {
    let variable = |text: &str, expected: Value, written: i32| {
        let mut own = fight();
        let value = by_bytecode(text, &mut own);
        assert!(same(value, expected), "{text}: {value:?}");
        assert_eq!(own.players[0].cells[FIRST_VARIABLE], written, "{text}");
    };
    variable("var(0) := 2+3", Int(5), 5);
    variable("var(0) := 1 = 1", Int(1), 1);
    variable("var(0) := 5 & 1", Int(1), 5);
    variable("var(0) := 1 && 2", Int(1), 1);
    variable("var(0) := 1.9", Int(1), 1);
    variable("var(0) := -1.9", Int(-1), -1);
    variable("var(1) := var(0) := 3", Int(3), 3);
    variable("var(60) := 1", Int(1), 0);
    variable("var(-1) := 1", Bottom, 0);
    variable("var(1/0) := 1", Bottom, 0);
    variable("var(0.9) := 7", Int(7), 7);
    variable("var(0) := 1/0", Int(0), 0);
    variable("(var(0) := 1) + (var(0) := 2)", Int(3), 2);
    let mut own = fight();
    assert_eq!(by_bytecode("fvar(0) := 3/2", &mut own), Float(1.0));
    assert_eq!(own.players[0].float_variables[0], 1.0);
    assert_eq!(by_bytecode("fvar(1) := 1", &mut own), Float(1.0));
    assert_eq!(by_bytecode("fvar(40) := 2", &mut own), Float(2.0));
    assert_eq!(by_bytecode("fvar(-1) := 2", &mut own), Bottom);
    assert!(own.players[0].float_variables.iter().all(|value| *value <= 1.0));
    // Past the int range, the int at that end.
    variable("var(0) := 2147483648.0", Int(i32::MAX), i32::MAX);
    variable("var(0) := -1.e38 * 10", Int(i32::MIN), i32::MIN);
}

#[test]
fn old_style_triggers_read_their_own_way() {
    let mut own = fight();
    own.players[0].cells[TIME] = 8;
    let holds = |text: &str, own: &mut simulated_fight::SimulatedFight| by_steps(text, own);
    // Element n starts at time n * 4 in the made-up fight.
    assert!(holds("animelem = 2", &mut own));
    assert!(
        holds("animelem >= 2", &mut own),
        "the operator before the number is ignored"
    );
    assert!(!holds("animelem = 1", &mut own));
    assert!(holds("animelem = 1, = 4", &mut own));
    assert!(holds("animelem = 1, >= 2", &mut own));
    assert!(holds("animelem = 1 >= 2", &mut own), "the comma is optional");
    assert!(holds("animelem = 1, 4", &mut own), "a bare number means =");
    assert!(holds("animelem = 1, [3, 5]", &mut own));
    assert!(!holds("animelem = 1, (4, 5)", &mut own));
    assert!(holds("timemod = 3, 2", &mut own));
    assert!(!holds("timemod = 3, 1", &mut own));
    // An operator before the divisor is read as `=`, whatever the docs say of it.
    assert!(holds("timemod != 3, 2", &mut own));
    assert!(!holds("timemod != 3, 1", &mut own));
    assert!(!holds("timemod <= 3, 5", &mut own));
    assert!(holds("timemod >= 3, 2", &mut own));
    assert!(!holds("timemod >= 3, 1", &mut own));
    // One after the comma is read.
    assert!(holds("timemod = 3, < 5", &mut own));
    assert!(!holds("timemod = 3, != 2", &mut own));
    // A number after it, a sign included, is its second part: this is `AnimElem = 2, = -1`.
    assert!(!holds("animelem = 2 - 1", &mut own));
    // A number after the comma belongs to the clause, and anything else is left alone.
    assert!(mugen_expressions::parse_expression("ifelse(animelem = 2, 1, 0)", &mut names()).is_err());
    assert!(holds("ifelse(animelem = 2, time, 0)", &mut own));
    assert!(holds("(animelem = 2) && time = 8", &mut own));
}

/// Irregular spellings, each read as the normal one beside it. Follows Ikemen-GO.
#[test]
fn old_style_triggers_read_irregular_spellings() {
    let same = [
        ("animelem = 2,", "animelem = 2"),
        ("animelem = 2,", "animelem = 2, 0"),
        ("(animelem = 2,)", "(animelem = 2)"),
        ("animelem = 2, && time = 8", "animelem = 2 && time = 8"),
        ("animelem = 1 = || animelem = 4", "animelem = 1, = 4"),
        ("animelem = 1, >= +2", "animelem = 1, >= 2"),
        ("animelem = 1, [ +3,+5 ]", "animelem = 1, [3,5]"),
        ("animelem = 1, = 4 && time = 7", "(animelem = 1, = 4) && time = 7"),
        ("projhit = 1,", "projhit = 1"),
        ("projguarded1234 = 0,", "projguarded1234 = 0"),
        ("projcontact = 1,", "projcontact = 1"),
    ];
    for (written, normal) in same {
        assert_eq!(parse(written), parse(normal), "{written}");
    }
    let mut own = fight();
    own.players[0].cells[TIME] = 8;
    let holds = |text: &str, own: &mut simulated_fight::SimulatedFight| by_steps(text, own);
    assert!(holds("animelem = 2,", &mut own));
    assert!(!holds("animelem = 1,", &mut own));
    assert!(holds("animelem = 2, && time = 8", &mut own));
    assert!(!holds("animelem = 2, && time = 7", &mut own));
    // The second `=` starts the clause, so this is element 3 at time 2, not an or.
    assert!(!holds("animelem = 3 = || animelem = 2", &mut own));
    assert!(holds("animelem = 3 || animelem = 2", &mut own));
    assert!(holds("animelem = 1, >= +2", &mut own));
    assert!(!holds("animelem = 1, [ +5,+6 ]", &mut own));
    // The comma of an outer function is still its own.
    assert!(holds("ifelse(animelem = 2, time, 0)", &mut own));
}

/// Follows Ikemen-GO: `<`, `>`, `<=` and `>=` take a number, `=` and `!=` a number or an
/// interval, and a number or an interval with no operator is compared with `=`. The comma before
/// the second part is optional, except before a bare one of `TimeMod`.
#[test]
fn the_second_part_of_an_old_style_trigger_takes_each_operator_with_or_without_a_comma() {
    let same = [
        ("animelem = 1 < 5", "animelem = 1, < 5"),
        ("animelem = 1 > 3", "animelem = 1, > 3"),
        ("animelem = 1 <= 4", "animelem = 1, <= 4"),
        ("animelem = 1 >= 4", "animelem = 1, >= 4"),
        ("animelem = 1 = 4", "animelem = 1, = 4"),
        ("animelem = 1 != 4", "animelem = 1, != 4"),
        ("animelem = 1 4", "animelem = 1, = 4"),
        ("animelem = 1, 4", "animelem = 1, = 4"),
        ("animelem = 1, -4", "animelem = 1, = -4"),
        ("animelem = 1 - 4", "animelem = 1, = -4"),
        ("animelem = 1, [3, 5]", "animelem = 1, = [3, 5]"),
        ("animelem = 1 [3, 5]", "animelem = 1, = [3, 5]"),
        ("animelem = 1 != [3, 5)", "animelem = 1, != [3, 5)"),
        ("timemod = 3 = 2", "timemod = 3, = 2"),
        ("timemod = 3 >= 1", "timemod = 3, >= 1"),
        ("projhit = 1 >= 2", "projhit = 1, >= 2"),
        ("projhit = 1, [2, 4]", "projhit = 1, = [2, 4]"),
        // Signs before each bound, and stray text before its comma and its end, as Ikemen-GO
        // reads them.
        ("animelem = 1, [ -+5 ,+-3 )", "animelem = 1, [-5, -3)"),
        ("animelem = 1, [3 x, 5 y]", "animelem = 1, [3, 5]"),
        ("animelem = 1, = abc 4", "animelem = 1, = 4"),
    ];
    for (written, normal) in same {
        assert_eq!(parse(written), parse(normal), "{written}");
    }
    let mut own = fight();
    own.players[0].cells[TIME] = 8;
    let holds = |text: &str, own: &mut simulated_fight::SimulatedFight| by_steps(text, own);
    // Element 1 started 4 ticks ago in the made-up fight.
    assert!(holds("animelem = 1 4", &mut own));
    assert!(!holds("animelem = 1 5", &mut own));
    assert!(holds("animelem = 1 < 5", &mut own));
    assert!(!holds("animelem = 1 < 4", &mut own));
    assert!(holds("animelem = 1 > 3", &mut own));
    assert!(holds("animelem = 1 <= 4", &mut own));
    assert!(holds("animelem = 1 != [5, 6]", &mut own));
    assert!(!holds("animelem = 1 != [4, 6]", &mut own));
    assert!(holds("animelem = 1, != (4, 5)", &mut own), "nothing is in it");
    assert!(holds("timemod = 3, (1, 3)", &mut own));
    let refused = [
        "timemod = 3 2",
        "timemod = 3 [1, 2]",
        "timemod = 3, x",
        "animelem = 1, < [3, 5]",
        "animelem = 1, [3 5]",
        "animelem = 1, [3, 5",
        "animelem = 1, = [x, 5]",
        "animelem = 1 =",
        "animelem = 1, (time)",
    ];
    for text in refused {
        assert!(
            mugen_expressions::parse_expression(text, &mut names()).is_err(),
            "{text} should not load"
        );
    }
    // A comma with no second part after it is left to what reads on.
    let list = mugen_expressions::parse_expression_list("animelem = 2, time", &mut names()).unwrap();
    assert_eq!(list.len(), 2);
}

/// Follows Ikemen-GO: any `+` before the number of a second part is passed over, then one `-` at
/// most is its sign. The bounds of an interval take any signs.
#[test]
fn the_number_of_a_second_part_has_one_minus_at_most() {
    let same = [
        ("animelem = 3, >= +4", "animelem = 3, >= 4"),
        ("animelem = 3, >= ++4", "animelem = 3, >= 4"),
        ("animelem = 3, >= +-4", "animelem = 3, >= -4"),
        ("animelem = 3, >= - 4", "animelem = 3, >= -4"),
        ("animelem = 3, = +4", "animelem = 3, = 4"),
        ("animelem = 3, [--1, 4]", "animelem = 3, [-1, 4]"),
    ];
    for (written, normal) in same {
        assert_eq!(parse(written), parse(normal), "{written}");
    }
    assert_ne!(parse("animelem = 3, >= -4"), parse("animelem = 3, >= 4"));
    for text in [
        "animelem = 3, >= -+4",
        "animelem = 3, < --4",
        "animelem = 3 = --1",
        "animelem = 3, != -+1",
        "timemod = 3, = --1",
        "projhit = 1, = -+2",
    ] {
        assert!(
            mugen_expressions::parse_expression(text, &mut names()).is_err(),
            "{text} should not load"
        );
    }
}

/// `Name`, its family and `StageVar` take `=` or `!=` and nothing else, as the docs say.
#[test]
fn a_name_is_compared_with_equal_or_not_equal_alone() {
    let mut own = fight();
    assert!(by_steps("name = \"a\"", &mut own));
    assert!(!by_steps("name = \"b\"", &mut own));
    assert!(by_steps("p2name != \"b\"", &mut own));
    assert!(!by_steps("authorname != \"a\"", &mut own));
    assert!(by_steps("stagevar(info.name) = \"a\"", &mut own));
    assert!(by_steps("stagevar(info.author) != \"b\"", &mut own));
    for text in [
        "name >= \"a\"",
        "name < \"a\"",
        "p2name > \"a\"",
        "stagevar(info.name) <= \"a\"",
        "name x = \"a\"",
        "name == \"a\"",
        "name ! = \"a\"",
        "name \"a\"",
    ] {
        assert!(
            mugen_expressions::parse_expression(text, &mut names()).is_err(),
            "{text} should not load"
        );
    }
}

/// Every trigger that takes a part reads X and Y, for every character, and no letter past Z.
/// What is on the stage has a depth, Z, too; what is on the screen has none, as in Ikemen-GO.
#[test]
fn a_part_is_x_y_or_z() {
    let triggers = [
        ("pos", true),
        ("vel", true),
        ("screenpos", false),
        ("camerapos", false),
        ("p2dist", true),
        ("p2bodydist", true),
        ("parentdist", true),
        ("rootdist", true),
        ("hitvel", true),
    ];
    for (trigger, has_depth) in triggers {
        for (axis, loads) in [("x", true), ("Y", true), ("z", has_depth), ("Z", has_depth)] {
            let text = format!("{trigger} {axis}");
            assert_eq!(
                mugen_expressions::parse_expression(&text, &mut names()).is_ok(),
                loads,
                "{text}"
            );
        }
        for axis in ["w", "xy", "1", ""] {
            let text = format!("{trigger} {axis}");
            assert!(
                mugen_expressions::parse_expression(&text, &mut names()).is_err(),
                "{text}"
            );
        }
    }
}

#[test]
fn the_names_an_expression_reads_are_known() {
    use mugen_expressions::is_trigger_name;
    for word in [
        "time",
        "Var",
        "ifelse",
        "abs",
        "pi",
        "e",
        "parent",
        "enemynear",
        "projhit",
        "animelem",
        "const",
        "ailevel",
    ] {
        assert!(is_trigger_name(word), "{word}");
    }
    for word in ["", "loor", "in", "acing", "projhitx", "nonsense", "f"] {
        assert!(!is_trigger_name(word), "{word}");
    }
}

#[test]
fn names_and_letters_compare_without_regard_to_case() {
    let mut own = fight();
    own.players[0].cells[STATE_NUMBER] = 20;
    assert!(by_steps("StateType = s", &mut own));
    assert!(by_steps("STATETYPE != A", &mut own));
    assert!(by_steps("MoveType = i", &mut own));
    assert!(by_steps("StateType = stand", &mut own), "its first letter counts");
    assert!(by_steps("MoveType != Attack", &mut own));
    assert!(by_steps("STATENO = 20", &mut own));
    assert!(by_steps("stateno=[10,20]", &mut own));
    assert!(by_steps("Vel X = 0", &mut own));
    assert!(by_steps("var (0) = 0", &mut own));
    assert!(by_steps("ifelse (1, 1, 0)", &mut own));
    assert!(!by_steps("command = \"x\"", &mut own));
    assert!(by_steps("command != \"x\"", &mut own));
    // Only what is right before the `=` counts: this is `=`. Follows Ikemen-GO.
    assert!(!by_steps("command ! = \"x\"", &mut own));
}

#[test]
fn expressions_that_dont_load_are_refused() {
    let refused = [
        "",
        "1e3",
        "0x10",
        "1.5.5",
        "5 5",
        "5abc",
        "5e",
        "+5",
        "3 * +5",
        "==",
        "1 == 1",
        "> = 1",
        "! = 1",
        "(1",
        "1)",
        "\"abc\"",
        "$a",
        "nonsense",
        "velocity.walk",
        "5 > [0,2]",
        "4 + [1,4)",
        "1 = [0,2] = (0,1)",
        "time = [1,2] && 1",
        "time = [1,2] + 3",
        "(1,2)",
        "1 + var(0) := 3",
        "time = var(0) := 3",
        "!var(0) := 3",
        "-var(0) := 3",
        "sysvar(0) := 1",
        "sysfvar(0) := 1",
        "parent,var(0) := 1",
        "5 := 1",
        "(var(0)) := 1",
        "parent(1),time",
        "playerid,time",
        "parent,(time)",
        "parent,-time",
        "parent,!time",
        "root,target,time",
        "statetype >= S",
        "statetype S",
        "movetype == A",
        "p2movetype < H",
        "teammode := single",
        "animelem = -1",
        "animelem = x",
        "animelem = (1)",
        "animelem = 0",
        "timemod = 4",
        "timemod > 4, 2",
        "timemod < 4, 2",
        "animelem = 2, >= x",
        "animelem = 2 = time",
        "projhit = 1, <",
        "timemod = 0, 1",
        "statetype = x",
        "movetype = q",
        "command = \"undefined\"",
        "const(nonsense)",
        "gethitvar(nonsense)",
        "posx",
        "pos(x)",
        "pos xyz",
        "stagevar(nonsense) = \"a\"",
        "teammode = nonsense",
        "physics = s",
        "const1080p(1)",
        "1, 2",
        "!",
        "time ! 1",
        // Follows Ikemen-GO: with a space inside, this isn't `!=`.
        "statetype! = A",
        "statetype ! = A",
        "movetype! = I",
        "var(0) ! := 1",
        "time = [1,2] !",
    ];
    for text in refused {
        assert!(
            mugen_expressions::parse_expression(text, &mut names()).is_err(),
            "{text} should not load"
        );
    }
}

#[test]
fn irregular_expressions_that_load_are_accepted() {
    let accepted = [
        "(1 = [0,2]) = (0,1)",
        "var(0) := 1 && 2",
        "1 && var(0) := 3",
        "1 || var(0) := 3",
        "(var(0) := 3) + 1",
        "ifelse(time = [1,2], 3, 4)",
        "parent,time + time",
        "helper(1),time",
        "helper(var(0)),life",
        "target,life",
        "enemy(1),life",
        "enemynear(0),statetype = S",
        "playerid(5),life",
        "partner,life",
        "root,winko",
        "Cond(NumHelper(40000), Helper(40000), Cond(1, fvar(1) = 0, 0), 0)",
        "projhit23200 = 1, >= 3",
        "projhit = 1",
        "projcontact = 1",
        "projguarded1234 = 0",
        "projhittime(1) >= 0",
        "hitdefattr = SC, NA, ST",
        "hitdefattr != S",
        "enemy, hitdefattr = SCA, AA, AP",
        "hitdefattr = SCA, NA, AP && movecontact",
        "const(size.height)",
        "const( velocity.jump.y )",
        "gethitvar(fall.envshake.ampl)",
        "stagevar(info.name) = \"a\"",
        "name = \"a\"",
        "p2name != \"a\"",
        "authorname = \"a\"",
        "teammode = simul",
        "pos z",
        "numhelper",
        "numhelper(1)",
        "numtarget(2)",
        "ishelper",
        "ishelper(2)",
        "numexplod(3)",
        "statetime",
        "standby",
        "enemy, standby",
        "gethitvar(fall.envshake.dir)",
        "gethitvar(xveladd) + gethitvar(fall.envshake.freq)",
        "helper(1.5),time",
        "statetype=S",
        "statetype != a",
        "pi",
        "e",
        "exp(1) + ln(2) + log(2,3) + sin(1) + cos(1) + tan(1) + asin(1) + acos(1) + atan(1)",
        "const240p(1) + const480p(1) + const720p(1)",
        "(time !) && 1",
        "(time !) = 1",
        "var(0) := time !",
        "time = (time !, 1)",
        "enemy, life !",
    ];
    for text in accepted {
        assert!(
            mugen_expressions::parse_expression(text, &mut names()).is_ok(),
            "{text} should load"
        );
    }
}

#[test]
fn several_parameters_split_at_the_commas_that_are_left() {
    let list = |text: &str| mugen_expressions::parse_expression_list(text, &mut names()).unwrap();
    assert_eq!(list("1, 2").len(), 2);
    assert_eq!(list("1,").len(), 2);
    assert_eq!(list("time !, (time!), 1 !").len(), 3);
    assert!(list(",1")[0].is_none());
    assert_eq!(list("helper(1),time, 2").len(), 2);
    assert_eq!(list("ifelse(1,2,3), (var(0) = [1,2]), 4").len(), 3);
    assert_eq!(mugen_expressions::without_resource_prefix("F60"), Some("60"));
    assert_eq!(mugen_expressions::without_resource_prefix("60"), None);
}

#[test]
fn parentheses_around_a_value_nest_one_level_each() {
    /// Reading what nests this deep takes more stack than a test thread has in a debug build:
    /// about 5 MB for functions inside each other, and a third of a megabyte in a release build.
    const DEEP_STACK_BYTES: usize = 16 << 20;
    std::thread::Builder::new()
        .stack_size(DEEP_STACK_BYTES)
        .spawn(nesting_is_limited)
        .unwrap()
        .join()
        .unwrap();
}

fn nesting_is_limited() {
    use mugen_expressions::MAXIMUM_NESTING;
    let loads = |text: &str| mugen_expressions::parse_expression(text, &mut names()).is_ok();
    // The whole expression is a level, and each pair of parentheses one more.
    let parenthesized = |levels: usize| format!("{}1{}", "(".repeat(levels - 1), ")".repeat(levels - 1));
    assert!(loads(&parenthesized(MAXIMUM_NESTING)));
    assert!(!loads(&parenthesized(MAXIMUM_NESTING + 1)));
    // So is each argument.
    let in_functions = |levels: usize| format!("{}1{}", "abs(".repeat(levels - 1), ")".repeat(levels - 1));
    assert!(loads(&in_functions(MAXIMUM_NESTING)));
    assert!(!loads(&in_functions(MAXIMUM_NESTING + 1)));
    // And each operator before a value, each `!` after one, and each operator after a run's first value.
    let prefixed = |levels: usize| format!("{}1", "~".repeat(levels - 1));
    assert!(loads(&prefixed(MAXIMUM_NESTING)));
    assert!(!loads(&prefixed(MAXIMUM_NESTING + 1)));
    let not_after = |levels: usize| format!("1{}", " !".repeat(levels - 1));
    assert!(loads(&not_after(MAXIMUM_NESTING)));
    assert!(!loads(&not_after(MAXIMUM_NESTING + 1)));
    // A run's last value is read a level below its last operator.
    let run = |levels: usize| format!("1{}", " + 1".repeat(levels - 2));
    assert!(loads(&run(MAXIMUM_NESTING)));
    assert!(!loads(&run(MAXIMUM_NESTING + 1)));
    // What nests deepest still runs.
    check(&parenthesized(MAXIMUM_NESTING), Int(1));
    check(&in_functions(MAXIMUM_NESTING), Int(1));
    check(&run(MAXIMUM_NESTING), Int(MAXIMUM_NESTING as i32 - 1));
    // 1 with an even number of nots after it is 1.
    check(
        &not_after(MAXIMUM_NESTING),
        Int((MAXIMUM_NESTING - 1).is_multiple_of(2) as i32),
    );
    // Each level is given back once read: a run of values nested a little loads, though all
    // their parentheses together are more than the limit.
    assert!(loads(&vec!["(((1)))"; MAXIMUM_NESTING / 2].join(" || ")));
}

#[test]
fn ai_level_says_who_plays_only_where_it_is_asked_to() {
    use mugen_expressions::cell::{AI_LEVEL, COMPUTER_LEVEL};
    use mugen_expressions::{Machine, ProgramBuilder, Trigger};

    /// A fight whose second player the computer plays at level 6, and reads 0 of itself.
    const LEVEL: i32 = 6;
    let value = |text: &str, tells: bool| {
        let mut names = names();
        names.tell_who_plays(tells);
        let node = parse_into(text, &mut names);
        names.tell_who_plays(false);
        let mut fight = fight();
        fight.players[1].cells[AI_LEVEL] = 0;
        fight.players[1].cells[COMPUTER_LEVEL] = LEVEL;
        let tree = tree_evaluator::evaluate(&node, names.texts(), &mut fight, 1);
        let mut builder = ProgramBuilder::new();
        let expression = builder.add_expression(&node).unwrap();
        let program = builder.build(&names);
        let bytecode = Machine::new().evaluate(&program, expression, 1, &mut fight);
        assert!(same(tree, bytecode), "{text}: {tree:?} and {bytecode:?}");
        bytecode
    };
    // A character's own computer player asking whether to play.
    assert_eq!(value("ailevel", false), Int(0));
    assert_eq!(value("ailevel > 0", false), Int(0));
    assert_eq!(value("enemy, cond(1, enemy, ailevel, -1)", false), Int(0));
    // Where it is asked what kind of fight this is.
    assert_eq!(value("ailevel", true), Int(LEVEL));
    assert_eq!(value("AILevel = [1, 8]", true), Int(1));
    assert_eq!(value("enemy, ailevel", true), Int(0), "the first player is a person's");
    assert_eq!(value("enemy, cond(1, enemy, ailevel, -1)", true), Int(LEVEL));

    let mut names = names();
    let plain = parse_into("ailevel", &mut names);
    names.tell_who_plays(true);
    let told = parse_into("ailevel", &mut names);
    let is = |node: &Node, wanted: Trigger| matches!(node, Node::Read { trigger, .. } if *trigger == wanted);
    assert!(is(&plain, Trigger::AiLevel) && is(&told, Trigger::ComputerLevel));
}
