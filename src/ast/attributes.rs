use crate::{
    ast::{SourceInfo, expressions::Expression},
    general::naming::QualifiedName,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub name: QualifiedName,
    pub parameters: Vec<Expression>,
    pub source: SourceInfo,
}

impl Attribute {
    pub fn new(name: QualifiedName, parameters: Vec<Expression>, source: SourceInfo) -> Self {
        Self {
            name,
            parameters,
            source,
        }
    }
}
