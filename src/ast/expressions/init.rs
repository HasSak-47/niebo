use std::fmt::Display;

use crate::{ast::expressions::Expression, general::types::typeid::TypeID};

#[derive(Debug, Clone, PartialEq)]
pub struct StructInit {
    pub id: TypeID,
    pub params: Vec<(String, Expression)>,
}

impl StructInit {
    pub fn new(id: TypeID) -> Self {
        Self {
            id,
            params: Vec::new(),
        }
    }
}

impl Display for StructInit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {{ {:?} }}", self.id, self.params)
    }
}
