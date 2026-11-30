use crate::ast::{Definition, Expression, Import, QualifiedName};

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub source: crate::ast::SourceInfo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    // DefinitionKind::Module, DefinitionKind::Trait, and impl blocks not allowed
    Import(Import),
    Definition(Definition),
    Expression(Expression),
    Break(Option<String>),
    Continue,
    Use(QualifiedName),
    Return(Option<Expression>),

    // return value for the block expression
    // no implicit returns! fuck you rust
    Value(Option<Expression>),
}

impl Statement {
    pub fn new(kind: StatementKind) -> Self {
        Self {
            kind,
            source: Default::default(),
        }
    }

    pub fn with_source(mut self, source: crate::ast::SourceInfo) -> Self {
        self.source = source;
        self
    }

    #[allow(non_snake_case)]
    pub fn Definition(value: Definition) -> Self {
        Self::new(StatementKind::Definition(value))
    }
    #[allow(non_snake_case)]
    pub fn Expression(value: Expression) -> Self {
        Self::new(StatementKind::Expression(value))
    }
    #[allow(non_snake_case)]
    pub fn Return(value: Option<Expression>) -> Self {
        Self::new(StatementKind::Return(value))
    }
    #[allow(non_snake_case)]
    pub fn Break(value: Option<String>) -> Self {
        Self::new(StatementKind::Break(value))
    }
}
