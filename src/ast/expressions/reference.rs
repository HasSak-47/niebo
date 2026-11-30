use std::fmt::Display;

use super::Expression;

#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    pub operand: Expression,
    pub mutable: bool,
}

impl Display for Reference {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.mutable {
            write!(f, "&mut {}", self.operand)
        } else {
            write!(f, "&{}", self.operand)
        }
    }
}
