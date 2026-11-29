use std::collections::{HashMap, HashSet};

use crate::general::naming::{QualifiedName, QualifiedNameSegment};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrimitiveTypeID {
    Bool,
    Int(usize),
    Isize,
    Uint(usize),
    Usize,
    Float(usize),
    Void,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct StructTypeID {
    pub members: Vec<(String, TypeID)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnionTypeID {
    pub members: Vec<(String, TypeID)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariantTypeID {
    pub members: Vec<(String, TypeID)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Params {
    name: Option<String>,
    ty: TypeID,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionType {
    pub params: Vec<Params>,
    pub ret_ty: Box<TypeID>,
    pub varidic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateID {
    pub restrictions: Vec<QualifiedName>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AssociatedTypeID {
    pub owner: Box<TypeID>,
    pub member: QualifiedNameSegment,
    pub trait_name: Option<QualifiedName>,
}

/**
 * this is like a QualifiedName but exclusive for types
 */
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TypeIDKind {
    Primitive(PrimitiveTypeID),
    Struct(StructTypeID),
    Array(Box<TypeID>),
    Union(UnionTypeID),
    Pointer(Box<TypeID>),
    MutablePointer(Box<TypeID>),
    Reference(Box<TypeID>),
    MutableReference(Box<TypeID>),
    Function(FunctionType),
    Template(TemplateID),
    SelfT,
    // A Custom type, like a struct Foo, enum Bar, type Baz
    Named(QualifiedName),
    Associated(AssociatedTypeID),
}

impl std::fmt::Display for TypeIDKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Primitive(PrimitiveTypeID::Int(prec)) => write!(f, "i{prec:?}")?,
            Self::MutablePointer(ty) => write!(f, "*mut {}", ty.kind)?,
            Self::Associated(ty) => write!(f, "{}::{}", ty.owner, ty.member)?,
            // too fucking lazyyy
            other => write!(f, "{other:?}")?,
        }
        return Ok(());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trait {
    functions: HashMap<String, FunctionType>,
    types: HashMap<String, TypeID>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeID {
    pub kind: TypeIDKind,
}

impl std::fmt::Display for TypeID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.kind)
    }
}

impl From<(String, TypeID)> for Params {
    fn from(value: (String, TypeID)) -> Self {
        return Params {
            name: Some(value.0),
            ty: value.1,
        };
    }
}

impl From<(Option<String>, TypeID)> for Params {
    fn from(value: (Option<String>, TypeID)) -> Self {
        return Params {
            name: value.0,
            ty: value.1,
        };
    }
}

impl From<TypeID> for Params {
    fn from(value: TypeID) -> Self {
        return Params {
            name: None,
            ty: value,
        };
    }
}

impl TypeID {
    fn no_type() -> TypeID {
        TypeID {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Void),
        }
    }

    pub fn primitive(p: PrimitiveTypeID) -> Self {
        Self {
            kind: TypeIDKind::Primitive(p),
            ..TypeID::no_type()
        }
    }

    pub fn int() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Int(32)),
            ..TypeID::no_type()
        }
    }

    pub fn uint() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Uint(32)),
            ..TypeID::no_type()
        }
    }

    pub fn usize_() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Isize),
            ..TypeID::no_type()
        }
    }

    pub fn isize_() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Usize),
            ..TypeID::no_type()
        }
    }

    pub fn int_p(prec: usize) -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Int(prec)),
            ..TypeID::no_type()
        }
    }

    pub fn uint_p(prec: usize) -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Uint(prec)),
            ..TypeID::no_type()
        }
    }

    pub fn float() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Float(32)),
            ..TypeID::no_type()
        }
    }

    pub fn float_p(prec: usize) -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Float(prec)),
            ..TypeID::no_type()
        }
    }

    pub fn bool() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Bool),
            ..TypeID::no_type()
        }
    }

    pub fn void() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Void),
            ..TypeID::no_type()
        }
    }

    pub fn struct_t(members: Vec<(String, TypeID)>) -> Self {
        Self {
            kind: TypeIDKind::Struct(StructTypeID { members }),
            ..TypeID::no_type()
        }
    }

    pub fn union(members: Vec<(String, TypeID)>) -> Self {
        Self {
            kind: TypeIDKind::Union(UnionTypeID { members }),
            ..TypeID::no_type()
        }
    }

    pub fn array(element: TypeID) -> Self {
        Self {
            kind: TypeIDKind::Array(Box::new(element)),
            ..TypeID::no_type()
        }
    }

    pub fn pointer(ty: TypeID) -> Self {
        Self {
            kind: TypeIDKind::Pointer(Box::new(ty)),
            ..TypeID::no_type()
        }
    }

    pub fn reference(ty: TypeID) -> Self {
        Self {
            kind: TypeIDKind::Reference(Box::new(ty)),
            ..TypeID::no_type()
        }
    }

    pub fn mutable_pointer(ty: TypeID) -> Self {
        Self {
            kind: TypeIDKind::MutablePointer(Box::new(ty)),
            ..TypeID::no_type()
        }
    }

    pub fn mutable_reference(ty: TypeID) -> Self {
        Self {
            kind: TypeIDKind::MutableReference(Box::new(ty)),
            ..TypeID::no_type()
        }
    }

    pub fn function<I: Into<Params>>(params: Vec<I>, ret_ty: TypeID, varidic: bool) -> Self {
        Self {
            kind: TypeIDKind::Function(FunctionType {
                params: params.into_iter().map(|a| a.into()).collect(),
                ret_ty: Box::new(ret_ty),
                varidic,
            }),
            ..TypeID::no_type()
        }
    }

    pub fn named(path: QualifiedName) -> Self {
        Self {
            kind: TypeIDKind::Named(path),
            ..TypeID::no_type()
        }
    }

    pub fn self_() -> Self {
        Self {
            kind: TypeIDKind::SelfT,
            ..TypeID::no_type()
        }
    }

    pub fn associated<M: Into<QualifiedNameSegment>>(
        owner: TypeID,
        member: M,
        trait_name: Option<QualifiedName>,
    ) -> Self {
        Self {
            kind: TypeIDKind::Associated(AssociatedTypeID {
                owner: Box::new(owner),
                member: member.into(),
                trait_name,
            }),
            ..TypeID::no_type()
        }
    }

    pub fn is_pointer(&self) -> bool {
        match &self.kind {
            TypeIDKind::Pointer(_) => true,
            TypeIDKind::MutablePointer(_) => true,
            _ => false,
        }
    }

    /**
    If A type can be thought as a generic type
    like:
     * `*const i32` === `*const T | where T = i32`
     * `i32[]` === `T[] | where T = i32`
     */
    pub fn is_template_like(&self) -> bool {
        match &self.kind {
            TypeIDKind::Pointer(_) => true,
            TypeIDKind::MutablePointer(_) => true,
            TypeIDKind::SelfT => true,
            TypeIDKind::Reference(_) => true,
            TypeIDKind::Array(_) => true,
            TypeIDKind::Function(_) => true,
            _ => false,
        }
    }

    pub fn template(restrictions: Vec<QualifiedName>) -> TypeID {
        TypeID {
            kind: TypeIDKind::Template(TemplateID { restrictions }),
        }
    }

    pub fn to_tempalte_like(&self) -> TypeID {
        match &self.kind {
            TypeIDKind::Pointer(_) => TypeID::pointer(TypeID::template(Vec::new())),
            TypeIDKind::MutablePointer(_) => TypeID::mutable_pointer(TypeID::template(Vec::new())),
            TypeIDKind::Reference(_) => TypeID::reference(TypeID::template(Vec::new())),
            TypeIDKind::Array(_) => TypeID::array(TypeID::template(Vec::new())),
            _ => Self::template(Vec::new()),
        }
    }
}

impl From<QualifiedName> for TypeID {
    fn from(path: QualifiedName) -> Self {
        TypeID {
            kind: TypeIDKind::Named(path),
            ..TypeID::no_type()
        }
    }
}
