//! Running a character's expressions allocates nothing, however many of them run.

mod support;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use mugen_expressions::{Machine, ProgramBuilder, TriggerLine};
use support::simulated_fight::SimulatedFight;
use support::*;

thread_local! {
    /// Allocations made on this thread: libtest's main thread allocates while a test runs, so
    /// each thread counts on its own. Made in place, so counting one allocates nothing.
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

/// Counts the allocations of each thread.
struct CountingAllocator;

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.with(|count| count.set(count.get() + 1));
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// How many allocations this thread has made.
fn allocations() -> usize {
    ALLOCATIONS.with(Cell::get)
}

#[test]
fn evaluating_allocates_nothing_on_any_path() {
    let lines = [
        "time > 1",
        "!ctrl || stateno = [1, 2]",
        "numhelper(3) = 0",
        "enemy,life > 0",
        "helper(99),time < 5",
        "partner,statetype = A",
        "random < var(1) * 2",
        "pos x > 0 && vel y < 0.5",
        "var(2) := var(2) + 1",
        "ifelse(time, 1.5, 2) > 1",
        "cond(time, 1, 2) = 1",
        "enemy,cond(1, var(0) := 3, 0)",
        "floor(vel x) = 0",
        "abs(1/0)",
        "log(2, 8) > 1",
        "2 ** 3 = 8",
        "name = \"a\"",
        "hitdefattr = SCA, NA",
        "animelem = 1, >= 0",
        "const(velocity.walk.fwd.x) > 0",
        "var(time % 60) = 0",
        "command = \"x\"",
    ];
    let mut names = names();
    let mut builder = ProgramBuilder::new();
    let state = builder.begin_state();
    for (number, line) in lines.iter().enumerate() {
        builder
            .add_controller(
                number as u32,
                &[TriggerLine {
                    group: 1,
                    node: parse_into(line, &mut names),
                }],
            )
            .unwrap();
    }
    builder.end_state().unwrap();
    let expressions: Vec<_> = lines
        .iter()
        .map(|line| builder.add_expression(&parse_into(line, &mut names)).unwrap())
        .collect();
    let program = builder.build(&names);
    let mut fight = SimulatedFight::new(1, Vec::new(), 0);
    let mut machine = Machine::new();

    let before = allocations();
    let mut fired = 0;
    for _ in 0..1000 {
        fight.begin_tick();
        let mut cursor = state.start();
        while machine.next_firing(&program, &mut cursor, 0, &mut fight).is_some() {
            fired += 1;
        }
        for expression in &expressions {
            machine.evaluate(&program, *expression, 0, &mut fight);
        }
    }
    let after = allocations();
    assert_eq!(after, before, "allocated while evaluating");
    assert!(fired > 0);
}
