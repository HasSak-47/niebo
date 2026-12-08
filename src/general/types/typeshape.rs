use super::typeid::TypeID;
use std::collections::{HashMap, HashSet};

use crate::general::{naming::QualifiedName, types::IntegerPrecision};
use std::fmt::Display;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrimitiveTypeShape {
    Bool,
    Int(IntegerPrecision),
    Uint(IntegerPrecision),
    Float(usize),
    Void,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct StructTypeShape {
    pub members: Vec<(String, TypeID)>,
}

impl StructTypeShape {
    pub fn get_member_type(&self, name: &String) -> Option<&TypeID> {
        for mem in &self.members {
            if mem.0 == *name {
                return Some(&mem.1);
            }
        }

        return None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnionTypeShape {
    pub members: Vec<(String, TypeID)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantTypeShape {
    pub members: Vec<(String, TypeID)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Params {
    name: Option<String>,
    ty: TypeID,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionType {
    pub params: Vec<Params>,
    pub ret_ty: Box<TypeShape>,
    pub varidic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateID {
    pub restrictions: Vec<QualifiedName>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    Primitive(PrimitiveTypeShape),
    Struct(StructTypeShape),
    Array(Box<TypeShape>),
    Union(UnionTypeShape),
    Variant(VariantTypeShape),
    Pointer(Box<TypeShape>),
    MutablePointer(Box<TypeShape>),
    Reference(Box<TypeShape>),
    MutableReference(Box<TypeShape>),
    Function(FunctionType),
    Template(TemplateID),
    // alias to a type
    Alias(Box<TypeID>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeShape {
    pub kind: TypeKind,
}

impl Display for TypeShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.kind {
            TypeKind::Primitive(PrimitiveTypeShape::Bool) => write!(f, "bool"),
            TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Bit(prec))) => {
                write!(f, "i{prec}")
            }
            TypeKind::Primitive(PrimitiveTypeShape::Uint(IntegerPrecision::Bit(prec))) => {
                write!(f, "u{prec}")
            }
            TypeKind::Primitive(PrimitiveTypeShape::Float(prec)) => write!(f, "f{prec}"),
            TypeKind::Primitive(PrimitiveTypeShape::Void) => write!(f, "void"),
            TypeKind::Struct(data) => write_shape_members(f, "struct", &data.members),
            TypeKind::Union(data) => write_shape_members(f, "union", &data.members),
            TypeKind::Variant(data) => write_shape_members(f, "variant", &data.members),
            TypeKind::Array(ty) => write!(f, "[{ty}]"),
            TypeKind::Pointer(ty) => write!(f, "*const {ty}"),
            TypeKind::MutablePointer(ty) => write!(f, "*mut {ty}"),
            TypeKind::Reference(ty) => write!(f, "&{ty}"),
            TypeKind::MutableReference(ty) => write!(f, "&mut {ty}"),
            TypeKind::Function(function) => {
                write!(f, "fn(")?;
                for (index, parameter) in function.params.iter().enumerate() {
                    if index != 0 {
                        write!(f, ", ")?;
                    }
                    if let Some(name) = &parameter.name {
                        write!(f, "{name}: ")?;
                    }
                    write!(f, "{}", parameter.ty)?;
                }
                if function.varidic {
                    if !function.params.is_empty() {
                        write!(f, ", ")?;
                    }
                    write!(f, "...")?;
                }
                write!(f, ") -> {}", function.ret_ty)
            }
            TypeKind::Template(template) => {
                write!(f, "template")?;
                if !template.restrictions.is_empty() {
                    write!(f, ": ")?;
                    for (index, restriction) in template.restrictions.iter().enumerate() {
                        if index != 0 {
                            write!(f, " + ")?;
                        }
                        write!(f, "{restriction}")?;
                    }
                }
                Ok(())
            }
            TypeKind::Alias(ty) => write!(f, "{ty}"),
            _ => todo!(),
        }
    }
}

fn write_shape_members(
    f: &mut std::fmt::Formatter<'_>,
    kind: &str,
    members: &[(String, TypeID)],
) -> std::fmt::Result {
    write!(f, "{kind} {{")?;
    for (index, (name, ty)) in members.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        write!(f, "{name}: {ty}")?;
    }
    write!(f, "}}")
}

impl TypeShape {
    fn no_type() -> TypeShape {
        TypeShape {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Void),
        }
    }

    pub fn alias(id: TypeID) -> TypeShape {
        TypeShape {
            kind: TypeKind::Alias(Box::new(id)),
        }
    }

    pub fn primitive(p: PrimitiveTypeShape) -> Self {
        Self {
            kind: TypeKind::Primitive(p),
            ..TypeShape::no_type()
        }
    }

    pub fn int() -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Bit(32))),
            ..TypeShape::no_type()
        }
    }

    pub fn uint() -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Uint(IntegerPrecision::Bit(32))),
            ..TypeShape::no_type()
        }
    }

    pub fn int_p(prec: usize) -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Bit(prec))),
            ..TypeShape::no_type()
        }
    }

    pub fn uint_p(prec: usize) -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Uint(IntegerPrecision::Bit(prec))),
            ..TypeShape::no_type()
        }
    }

    pub fn float() -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Float(32)),
            ..TypeShape::no_type()
        }
    }

    pub fn float_p(prec: usize) -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Float(prec)),
            ..TypeShape::no_type()
        }
    }

    pub fn bool() -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Bool),
            ..TypeShape::no_type()
        }
    }

    pub fn void() -> Self {
        Self {
            kind: TypeKind::Primitive(PrimitiveTypeShape::Void),
            ..TypeShape::no_type()
        }
    }

    pub fn struct_t(members: Vec<(String, TypeID)>) -> Self {
        Self {
            kind: TypeKind::Struct(StructTypeShape { members }),
            ..TypeShape::no_type()
        }
    }

    pub fn union(members: Vec<(String, TypeID)>) -> Self {
        Self {
            kind: TypeKind::Union(UnionTypeShape { members }),
            ..TypeShape::no_type()
        }
    }

    pub fn array(element: TypeShape) -> Self {
        Self {
            kind: TypeKind::Array(Box::new(element)),
            ..TypeShape::no_type()
        }
    }

    pub fn pointer(ty: TypeShape) -> Self {
        Self {
            kind: TypeKind::Pointer(Box::new(ty)),
            ..TypeShape::no_type()
        }
    }

    pub fn reference(ty: TypeShape) -> Self {
        Self {
            kind: TypeKind::Reference(Box::new(ty)),
            ..TypeShape::no_type()
        }
    }

    pub fn mutable_pointer(ty: TypeShape) -> Self {
        Self {
            kind: TypeKind::MutablePointer(Box::new(ty)),
            ..TypeShape::no_type()
        }
    }

    pub fn mutable_reference(ty: TypeShape) -> Self {
        Self {
            kind: TypeKind::MutableReference(Box::new(ty)),
            ..TypeShape::no_type()
        }
    }

    pub fn function<I: Into<Params>>(params: Vec<I>, ret_ty: TypeShape, varidic: bool) -> Self {
        Self {
            kind: TypeKind::Function(FunctionType {
                params: params.into_iter().map(|a| a.into()).collect(),
                ret_ty: Box::new(ret_ty),
                varidic,
            }),
            ..TypeShape::no_type()
        }
    }

    pub fn is_pointer(&self) -> bool {
        match &self.kind {
            TypeKind::Pointer(_) => true,
            TypeKind::MutablePointer(_) => true,
            _ => false,
        }
    }

    pub fn template(restrictions: Vec<QualifiedName>) -> TypeShape {
        TypeShape {
            kind: TypeKind::Template(TemplateID { restrictions }),
        }
    }

    pub fn sizeof(&self) -> usize {
        match self.kind {
            TypeKind::Reference(_)
            | TypeKind::MutableReference(_)
            | TypeKind::Pointer(_)
            | TypeKind::MutablePointer(_) => size_of::<*const i32>(),
            TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Bit(prec))) => prec,
            _ => todo!(),
        }
    }
}
