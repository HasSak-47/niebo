pub mod attributes;
pub mod desugar;
pub mod expressions;
pub mod function;
pub mod module;
pub mod project;
pub mod statements;
pub mod traits;

use module::*;

use anyhow::Result;

use crate::general::{
    naming::QualifiedName,
    types::{
        templates::{Restriction, TemplateRes},
        typeid::*,
        typeshape::TypeShape,
    },
};
use function::*;
use std::{fmt::Display, ops::Range, path::PathBuf};

use expressions::Expression;

use traits::Trait;

pub use attributes::Attribute;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceInfo {
    pub file: Option<PathBuf>,
    pub span: Range<usize>,
    pub line: usize,
    pub column: usize,
}

impl SourceInfo {
    pub fn new<P: Into<PathBuf>>(file: P, span: Range<usize>, line: usize, column: usize) -> Self {
        Self {
            file: Some(file.into()),
            span,
            line,
            column,
        }
    }

    pub fn generated() -> Self {
        Self::default()
    }

    pub fn from_pest_span(span: pest::Span<'_>) -> Self {
        let (line, column) = span.start_pos().line_col();
        Self {
            file: None,
            span: span.start()..span.end(),
            line,
            column,
        }
    }
}

// WARN: bad default!
#[derive(Debug, Default, Clone, PartialEq)]
pub enum Visibility {
    Private,
    Module,
    #[default]
    Public,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub mutable: bool,
    pub value: Expression,
    pub ty: Option<TypeID>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Implementation {
    pub target: QualifiedName,
    pub definitions: Vec<Definition>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TraitImplementation {
    pub trait_path: QualifiedName,
    pub target: TypeID,
    pub templates: TemplateRes,
    pub definitions: Vec<Definition>,
}

macro_rules! into_definition {
    ($ty: tt) => {
        impl From<$ty> for DefinitionKind {
            fn from(value: $ty) -> Self {
                Self::$ty(value)
            }
        }
    };
}

into_definition!(FunctionDeclaration);
into_definition!(FunctionDefinition);
into_definition!(Variable);
into_definition!(Module);
into_definition!(Trait);
into_definition!(Implementation);
into_definition!(TraitImplementation);

#[derive(Debug, Clone, PartialEq)]
pub enum DefinitionKind {
    Variable(Variable),
    Type(TypeShape),
    FunctionDefinition(FunctionDefinition),
    FunctionDeclaration(FunctionDeclaration),
    Module(Module),
    Trait(Trait),
    Implementation(Implementation),
    TraitImplementation(TraitImplementation),

    // hidden definitions used for c symbol resolution
    FunctionC(FunctionC),
    VarC(Variable),
    // MacroC(Variable),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Definition {
    pub kind: DefinitionKind,
    pub visibility: Visibility,
    pub name: QualifiedName,
    pub source: SourceInfo,
}

impl Display for Definition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::general::source_formatter::SourceFormatter::fmt_source(self, f, 0)
    }
}

impl Definition {
    pub fn module<S: Into<String>>(ident: S, module: Module) -> Self {
        return Self {
            kind: DefinitionKind::Module(module),
            name: QualifiedName::from(ident.into()),
            visibility: Visibility::Public,
            source: SourceInfo::default(),
        };
    }
    pub fn type_def<S: Into<String>>(ident: S, ty: TypeShape, visibility: Visibility) -> Self {
        return Self {
            name: QualifiedName::from(ident.into()),
            kind: DefinitionKind::Type(ty),
            visibility,
            source: SourceInfo::default(),
        };
    }
    pub fn variable<S: Into<String>, T: Into<TypeID>>(
        ident: S,
        value: Expression,
        mutable: bool,
        ty: Option<T>,
    ) -> Result<Definition> {
        return Ok(Self {
            kind: DefinitionKind::Variable(Variable {
                mutable: mutable,
                value: value,
                ty: ty.and_then(|k| Some(k.into())),
            }),
            visibility: Visibility::Public,
            name: QualifiedName::from(ident.into()),
            source: SourceInfo::default(),
        });
    }

    pub fn variable_with_mut<S: Into<String>, T: Into<TypeID>>(
        ident: S,
        value: Expression,
        ty: Option<T>,
        mutable: bool,
    ) -> Result<Definition> {
        let ty = ty.and_then(|t| Some(t.into()));

        return Ok(Self {
            kind: DefinitionKind::Variable(Variable { mutable, value, ty }),
            visibility: Visibility::Public,
            name: QualifiedName::from(ident.into()),
            source: SourceInfo::default(),
        });
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Import {
    pub c_import: bool,
    pub path: QualifiedName,
}

impl Display for Import {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.c_import {
            write!(f, "header {}", self.path)
        } else {
            write!(f, "import {}", self.path)
        }
    }
}

impl Import {
    pub fn c_import(path: QualifiedName) -> Self {
        // c imports only have 2 path members
        assert!(path.v.len() == 2);
        return Self {
            c_import: true,
            path,
        };
    }

    pub fn niebo_import(path: QualifiedName) -> Self {
        return Self {
            c_import: false,
            path,
        };
    }
}
