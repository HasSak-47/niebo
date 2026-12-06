use std::{fmt::Display, str::FromStr};

use crate::general::types::typeid::TypeID;

use super::Expression;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntrinsicKind {
    PrimitiveCoersion(TypeID),
    PtrCastring(TypeID),

    Copy,
    IndexPtr,

    Neg,
    Add,
    Sub,
    Mul,
    Div,
    Mod,

    Eq,
    NEq,
    LEq,
    GEq,
    Les,
    Gre,
}
impl Display for IntrinsicKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self)
    }
}

impl FromStr for IntrinsicKind {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        return Ok(match value {
            "copy" => IntrinsicKind::Copy,
            "index_ptr" => IntrinsicKind::IndexPtr,

            "neg" => IntrinsicKind::Neg,
            "add" => IntrinsicKind::Add,
            "sub" => IntrinsicKind::Sub,
            "mul" => IntrinsicKind::Mul,
            "div" => IntrinsicKind::Div,
            "mod" => IntrinsicKind::Mod,

            "eq" => IntrinsicKind::Eq,
            "neq" => IntrinsicKind::NEq,
            "leq" => IntrinsicKind::LEq,
            "geq" => IntrinsicKind::GEq,
            "les" => IntrinsicKind::Les,
            "gre" => IntrinsicKind::Gre,
            td => todo!("{td:?}"),
        });
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Intrinsic {
    pub kind: IntrinsicKind,
    pub parameters: Vec<Expression>,
}

impl Display for Intrinsic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "@{}({:?})", self.kind, self.parameters)
    }
}

impl Intrinsic {
    pub fn new(kind: IntrinsicKind, parameters: Vec<Expression>) -> Self {
        Self { kind, parameters }
    }
}
