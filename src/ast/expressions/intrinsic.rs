use std::fmt::Display;

use crate::general::{naming::QualifiedName, types::typeid::TypeID};

use super::Expression;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntrinsicKind {
    Deref,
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

impl IntrinsicKind {
    pub fn from_qn(value: QualifiedName) -> anyhow::Result<Self> {
        let s = value.get(0);
        return Ok(match s.ident.as_str() {
            "copy" => IntrinsicKind::Copy,
            "index_ptr" => IntrinsicKind::IndexPtr,
            "deref" => IntrinsicKind::Deref,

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
            "into" => IntrinsicKind::PrimitiveCoersion(s.template_spec[0].clone()),
            "ptr_into" => IntrinsicKind::PtrCastring(s.template_spec[0].clone()),

            fuck => unreachable!("{fuck}"),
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
