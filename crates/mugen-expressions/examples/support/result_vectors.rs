//! Expressions whose answers must come out the same, to the bit, on every platform: floats at
//! their edges, what happens when numbers don't fit, and every math function.

use mugen_expressions::{parse_expression, Machine, Names, ProgramBuilder, Value};

use crate::simulated_fight::SimulatedFight;

const VECTORS: &[&str] = &[
    "1.5 + 2.25",
    "0.1 + 0.2",
    "0.1 * 0.2",
    "1.0 / 3",
    "2.0 / 3",
    "1000000.0 * 1000000.0",
    "16777216.0 + 1",
    "16777217 + 0.0",
    "1.e38 * 10",
    "-1.e38 * 10",
    "1.e38 * 1.e38 - 1.e38 * 1.e38",
    // Subnormals, which a CPU's vector unit may flush to zero, and which must survive here.
    "1.e-40",
    "1.e-40 * 2",
    "1.e-40 / 2",
    "1.e-40 + 1.e-40",
    "1.e-38 / 100",
    "1.e-45",
    "1.e-46",
    "1.e-40 > 0",
    "(1.e-38 / 100) * 100",
    "-1.e-40",
    "1.e-40 = 0",
    "ifelse(1.e-40, 1, 2)",
    "!1.e-40",
    // What doesn't fit an int.
    "var(0) := 2147483648.0",
    "var(0) := -2147483904.0",
    "var(0) := 1.e38",
    "var(0) := 1.e38 * 10",
    "var(0) := 2.5",
    "var(0) := -2.5",
    "floor(1.e10)",
    "ceil(-1.e10)",
    "floor(2147483648.0)",
    "floor(-2.5)",
    "ceil(-2.5)",
    "floor(2.5)",
    "ceil(2.5)",
    "2147483647 + 1",
    "-2147483647 - 2",
    "2147483647 * 2",
    "2**31",
    "(-2)**33",
    "2**62",
    "abs(-2147483647 - 1)",
    // Every function, at a few points.
    "sin(1)",
    "sin(0.5)",
    "sin(100)",
    "sin(1.e-40)",
    "cos(1)",
    "cos(0.5)",
    "cos(100)",
    "tan(1)",
    "tan(0.5)",
    "tan(100)",
    "asin(0.5)",
    "asin(1)",
    "asin(1.5)",
    "acos(0.5)",
    "acos(-1)",
    "atan(1)",
    "atan(1000)",
    "exp(1)",
    "exp(0.5)",
    "exp(100)",
    "exp(1000)",
    "exp(-1000)",
    "ln(2)",
    "ln(1000)",
    "ln(0.5)",
    "log(2, 64)",
    "log(10, 1000)",
    "log(3, 10)",
    "pi",
    "e",
    "2**0.5",
    "2.0**2",
    "0.5**3",
    "10**0.3",
    "2**-1",
    "2**-30",
    "1.5**1.5",
    "(-8)**3",
    "(-1)**.5",
    "0**-1",
    "abs(-1.5)",
    "floor(pi * 100)",
    "ceil(e * 100)",
    "sin(pi)",
    "cos(pi)",
    "exp(ln(10))",
    // Units, through both a conversion and a narrowing to 32 bits.
    "const720p(1)",
    "const720p(3)",
    "const480p(7)",
    "const240p(11)",
    "const(velocity.walk.fwd.x)",
    "const(size.height)",
    "const(size.attack.dist)",
    "const(data.life)",
    "gethitvar(xvel)",
    "gethitvar(fall.envshake.ampl)",
    "pos x",
    "pos y",
    "vel x",
    "vel y",
    "p2dist x",
    "p2bodydist x",
    "screenpos x",
    "gamewidth",
    "frontedgedist",
    "backedgebodydist",
    // A long way round.
    "fvar(1) := sin(var(1) := 3) * 1.5 + exp(0.25)",
    "fvar(1) * fvar(1) / 3",
    "var(1) * 1.1",
    "(var(1) * 1.1) % 2",
    "floor(fvar(1) * 1000) % 7",
    "random",
    "random * 1.5",
    "random < 500",
];

const FNV_OFFSET: u32 = 0x811C_9DC5;
const FNV_PRIME: u32 = 0x0100_0193;

/// Every answer, as one number. Any answer that differs in any bit changes it.
pub fn results_checksum() -> u32 {
    let mut names = Names::default();
    let mut builder = ProgramBuilder::new();
    let expressions: Vec<_> = VECTORS
        .iter()
        .map(|text| {
            let node = parse_expression(text, &mut names).unwrap_or_else(|error| panic!("{text}: {error}"));
            builder.add_expression(&node).unwrap()
        })
        .collect();
    let program = builder.build(&names);
    let mut fight = SimulatedFight::new(0, Vec::new(), 0);
    let mut machine = Machine::new();
    let mut checksum = FNV_OFFSET;
    for _ in 0..3 {
        fight.begin_tick();
        for expression in &expressions {
            let (kind, bits) = match machine.evaluate(&program, *expression, 0, &mut fight) {
                Value::Int(value) => (0, value as u32),
                Value::Float(value) if value.is_nan() => (1, f32::NAN.to_bits()),
                Value::Float(value) => (1, value.to_bits()),
                Value::Bottom => (2, 0),
            };
            for word in [kind, bits] {
                checksum = (checksum ^ word).wrapping_mul(FNV_PRIME);
            }
        }
    }
    checksum
}
