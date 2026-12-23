//! M.U.G.E.N trigger expressions: reading them when a character loads, and evaluating
//! them every tick.
//!
//! [`parse_expression`] turns text into a [`Node`], a [`ProgramBuilder`] turns a character's
//! nodes into a [`TriggerProgram`], and a [`Machine`] runs that over a [`TriggerSource`].

#![cfg_attr(doctest, doc = include_str!("../README.md"))]

mod assembler;
pub mod cell;
mod const_key;
mod expression_error;
mod hit_attributes;
mod hit_var_key;
mod instruction;
mod integer_range;
mod machine;
mod math_function;
mod names;
mod node;
mod node_analysis;
mod parameter_keys;
mod possible_values;
mod program;
mod tokenizer;
mod tree_builder;
mod trigger;
mod trigger_source;
mod value;

pub use const_key::{ConstKey, ConstKeyInfo, CONST_KEYS};
pub use expression_error::ExpressionError;
pub use hit_attributes::HitAttributes;
pub use hit_var_key::HitVarKey;
pub use integer_range::IntegerRange;
pub use machine::{Machine, ProgramCursor, FLOAT_VARIABLE_COUNT};
pub use names::Names;
pub use node::{BinaryOperator, MathFunction, Node, Redirection, UnaryOperator, VariableKind};
pub use parameter_keys::{is_expression_parameter, without_resource_prefix};
pub use possible_values::PossibleValues;
pub use program::{ExpressionId, ProgramBuilder, StateProgram, TriggerLine, TriggerProgram};
pub use tree_builder::{is_trigger_name, parse_expression, parse_expression_list, MAXIMUM_NESTING};
pub use trigger::{
    Axis, MoveType, NameOwner, ProjectileContact, ScreenAxis, StageKey, StateType, TeamMode, Trigger, Unit, ValueType,
};
pub use trigger_source::{PlayerIndex, StoredValue, TriggerSource};
pub use value::{truncate, Value};
