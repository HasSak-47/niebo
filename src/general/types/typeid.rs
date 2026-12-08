use std::collections::HashMap;

use crate::general::naming::{QualifiedName, QualifiedNameSegment};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IntegerPrecision {
    Bit(usize),
    Size,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PrimitiveTypeID {
    Bool,
    Int(IntegerPrecision),
    Uint(IntegerPrecision),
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
pub struct Params {
    pub name: Option<String>,
    pub ty: TypeID,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FunctionType {
    pub params: Vec<Params>,
    pub ret_ty: Box<TypeID>,
    pub varidic: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateID {
    pub name: String,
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
            Self::Template(TemplateID { name }) => write!(f, "{name}"),
            Self::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Bit(prec))) => {
                write!(f, "i{prec}")
            }
            Self::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Bit(prec))) => {
                write!(f, "u{prec}")
            }
            Self::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Size)) => write!(f, "isize"),
            Self::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Size)) => write!(f, "usize"),
            Self::Primitive(PrimitiveTypeID::Bool) => write!(f, "bool"),
            Self::Primitive(PrimitiveTypeID::Float(prec)) => write!(f, "f{prec}"),
            Self::Primitive(PrimitiveTypeID::Void) => write!(f, "void"),
            Self::Pointer(ty) => write!(f, "*const {ty}"),
            Self::MutablePointer(ty) => write!(f, "*mut {ty}"),
            Self::Reference(ty) => write!(f, "&{ty}"),
            Self::MutableReference(ty) => write!(f, "&mut {ty}"),
            Self::Array(ty) => write!(f, "[{ty}]"),
            Self::Struct(data) => write_members(f, "struct", &data.members),
            Self::Union(data) => write_members(f, "union", &data.members),
            Self::Function(function) => write_function(f, function),
            Self::SelfT => write!(f, "Self"),
            Self::Named(name) => write!(f, "{name}"),
            Self::Associated(ty) => {
                if let Some(trait_name) = &ty.trait_name {
                    write!(f, "<{} as {}>::{}", ty.owner, trait_name, ty.member)
                } else {
                    write!(f, "{}::{}", ty.owner, ty.member)
                }
            }
        }
    }
}

fn write_function(f: &mut std::fmt::Formatter<'_>, function: &FunctionType) -> std::fmt::Result {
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

fn write_members(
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

    #[allow(dead_code)]
    pub fn primitive(p: PrimitiveTypeID) -> Self {
        Self {
            kind: TypeIDKind::Primitive(p),
            ..TypeID::no_type()
        }
    }

    #[allow(dead_code)]
    pub fn int() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Bit(32))),
            ..TypeID::no_type()
        }
    }
    #[allow(dead_code)]
    pub fn uint() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Bit(32))),
            ..TypeID::no_type()
        }
    }

    pub fn usize_() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Size)),
            ..TypeID::no_type()
        }
    }

    pub fn isize_() -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Size)),
            ..TypeID::no_type()
        }
    }

    pub fn int_p(prec: usize) -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Bit(prec))),
            ..TypeID::no_type()
        }
    }

    pub fn uint_p(prec: usize) -> Self {
        Self {
            kind: TypeIDKind::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Bit(prec))),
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
            TypeIDKind::Template(_) | TypeIDKind::SelfT => true,
            TypeIDKind::Array(inner)
            | TypeIDKind::Pointer(inner)
            | TypeIDKind::MutablePointer(inner)
            | TypeIDKind::Reference(inner)
            | TypeIDKind::MutableReference(inner) => inner.is_template_like(),
            TypeIDKind::Function(function) => {
                function
                    .params
                    .iter()
                    .any(|param| param.ty.is_template_like())
                    || function.ret_ty.is_template_like()
            }
            TypeIDKind::Named(name) => name
                .v
                .iter()
                .any(|segment| segment.template_spec.iter().any(TypeID::is_template_like)),
            TypeIDKind::Associated(associated) => associated.owner.is_template_like(),
            TypeIDKind::Struct(data) => data
                .members
                .iter()
                .any(|(_, member)| member.is_template_like()),
            TypeIDKind::Union(data) => data
                .members
                .iter()
                .any(|(_, member)| member.is_template_like()),
            _ => false,
        }
    }

    pub fn substitute_templates(&self, substitutions: &HashMap<String, TypeID>) -> TypeID {
        let substitute_name = |name: &QualifiedName| QualifiedName {
            v: name
                .v
                .iter()
                .map(|segment| QualifiedNameSegment {
                    ident: segment.ident.clone(),
                    template_spec: segment
                        .template_spec
                        .iter()
                        .map(|ty| ty.substitute_templates(substitutions))
                        .collect(),
                })
                .collect(),
        };

        match &self.kind {
            TypeIDKind::Template(template) => substitutions
                .get(&template.name)
                .cloned()
                .unwrap_or_else(|| self.clone()),
            TypeIDKind::Array(inner) => TypeID::array(inner.substitute_templates(substitutions)),
            TypeIDKind::Pointer(inner) => {
                TypeID::pointer(inner.substitute_templates(substitutions))
            }
            TypeIDKind::MutablePointer(inner) => {
                TypeID::mutable_pointer(inner.substitute_templates(substitutions))
            }
            TypeIDKind::Reference(inner) => {
                TypeID::reference(inner.substitute_templates(substitutions))
            }
            TypeIDKind::MutableReference(inner) => {
                TypeID::mutable_reference(inner.substitute_templates(substitutions))
            }
            TypeIDKind::Function(function) => TypeID {
                kind: TypeIDKind::Function(FunctionType {
                    params: function
                        .params
                        .iter()
                        .map(|param| Params {
                            name: param.name.clone(),
                            ty: param.ty.substitute_templates(substitutions),
                        })
                        .collect(),
                    ret_ty: Box::new(function.ret_ty.substitute_templates(substitutions)),
                    varidic: function.varidic,
                }),
            },
            TypeIDKind::Named(name) => TypeID::named(substitute_name(name)),
            TypeIDKind::Associated(associated) => TypeID {
                kind: TypeIDKind::Associated(AssociatedTypeID {
                    owner: Box::new(associated.owner.substitute_templates(substitutions)),
                    member: QualifiedNameSegment {
                        ident: associated.member.ident.clone(),
                        template_spec: associated
                            .member
                            .template_spec
                            .iter()
                            .map(|ty| ty.substitute_templates(substitutions))
                            .collect(),
                    },
                    trait_name: associated.trait_name.as_ref().map(substitute_name),
                }),
            },
            TypeIDKind::Struct(data) => TypeID::struct_t(
                data.members
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.substitute_templates(substitutions)))
                    .collect(),
            ),
            TypeIDKind::Union(data) => TypeID::union(
                data.members
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.substitute_templates(substitutions)))
                    .collect(),
            ),
            _ => self.clone(),
        }
    }

    pub fn substitute_self(&self, concrete: &TypeID) -> TypeID {
        let substitute_name = |name: &QualifiedName| QualifiedName {
            v: name
                .v
                .iter()
                .map(|segment| QualifiedNameSegment {
                    ident: segment.ident.clone(),
                    template_spec: segment
                        .template_spec
                        .iter()
                        .map(|ty| ty.substitute_self(concrete))
                        .collect(),
                })
                .collect(),
        };

        match &self.kind {
            TypeIDKind::SelfT => concrete.clone(),
            TypeIDKind::Array(inner) => TypeID::array(inner.substitute_self(concrete)),
            TypeIDKind::Pointer(inner) => TypeID::pointer(inner.substitute_self(concrete)),
            TypeIDKind::MutablePointer(inner) => {
                TypeID::mutable_pointer(inner.substitute_self(concrete))
            }
            TypeIDKind::Reference(inner) => TypeID::reference(inner.substitute_self(concrete)),
            TypeIDKind::MutableReference(inner) => {
                TypeID::mutable_reference(inner.substitute_self(concrete))
            }
            TypeIDKind::Function(function) => TypeID {
                kind: TypeIDKind::Function(FunctionType {
                    params: function
                        .params
                        .iter()
                        .map(|param| Params {
                            name: param.name.clone(),
                            ty: param.ty.substitute_self(concrete),
                        })
                        .collect(),
                    ret_ty: Box::new(function.ret_ty.substitute_self(concrete)),
                    varidic: function.varidic,
                }),
            },
            TypeIDKind::Named(name) => TypeID::named(substitute_name(name)),
            TypeIDKind::Associated(associated) => TypeID {
                kind: TypeIDKind::Associated(AssociatedTypeID {
                    owner: Box::new(associated.owner.substitute_self(concrete)),
                    member: QualifiedNameSegment {
                        ident: associated.member.ident.clone(),
                        template_spec: associated
                            .member
                            .template_spec
                            .iter()
                            .map(|ty| ty.substitute_self(concrete))
                            .collect(),
                    },
                    trait_name: associated.trait_name.as_ref().map(substitute_name),
                }),
            },
            TypeIDKind::Struct(data) => TypeID::struct_t(
                data.members
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.substitute_self(concrete)))
                    .collect(),
            ),
            TypeIDKind::Union(data) => TypeID::union(
                data.members
                    .iter()
                    .map(|(name, ty)| (name.clone(), ty.substitute_self(concrete)))
                    .collect(),
            ),
            _ => self.clone(),
        }
    }

    pub fn template(name: String) -> TypeID {
        TypeID {
            kind: TypeIDKind::Template(TemplateID { name }),
        }
    }

    /**
     * matches if the pattern of two types is the same
     * eg: *mut T has the same shape as *mut i32
     */

    pub fn match_type_pattern(
        pattern: &TypeID,
        concrete: &TypeID,
        substitutions: &mut HashMap<String, TypeID>,
    ) -> bool {
        fn match_name(
            pattern: &QualifiedName,
            concrete: &QualifiedName,
            substitutions: &mut HashMap<String, TypeID>,
        ) -> bool {
            pattern.v.len() == concrete.v.len()
                && pattern
                    .v
                    .iter()
                    .zip(&concrete.v)
                    .all(|(pattern, concrete)| {
                        pattern.ident == concrete.ident
                            && pattern.template_spec.len() == concrete.template_spec.len()
                            && pattern
                                .template_spec
                                .iter()
                                .zip(&concrete.template_spec)
                                .all(|(pattern, concrete)| {
                                    match_pattern(pattern, concrete, substitutions)
                                })
                    })
        }

        fn match_members(
            pattern: &[(String, TypeID)],
            concrete: &[(String, TypeID)],
            substitutions: &mut HashMap<String, TypeID>,
        ) -> bool {
            pattern.len() == concrete.len()
                && pattern.iter().zip(concrete).all(
                    |((pattern_name, pattern_ty), (concrete_name, concrete_ty))| {
                        pattern_name == concrete_name
                            && match_pattern(pattern_ty, concrete_ty, substitutions)
                    },
                )
        }

        fn match_pattern(
            pattern: &TypeID,
            concrete: &TypeID,
            substitutions: &mut HashMap<String, TypeID>,
        ) -> bool {
            match (&pattern.kind, &concrete.kind) {
                (TypeIDKind::Template(template), _) => match substitutions.get(&template.name) {
                    Some(previous) => previous == concrete,
                    None => {
                        substitutions.insert(template.name.clone(), concrete.clone());
                        true
                    }
                },
                (TypeIDKind::Array(a), TypeIDKind::Array(b))
                | (TypeIDKind::Pointer(a), TypeIDKind::Pointer(b))
                | (TypeIDKind::MutablePointer(a), TypeIDKind::MutablePointer(b))
                | (TypeIDKind::Reference(a), TypeIDKind::Reference(b))
                | (TypeIDKind::MutableReference(a), TypeIDKind::MutableReference(b)) => {
                    match_pattern(a, b, substitutions)
                }
                (TypeIDKind::Named(a), TypeIDKind::Named(b)) => match_name(a, b, substitutions),
                (TypeIDKind::Struct(a), TypeIDKind::Struct(b)) => {
                    match_members(&a.members, &b.members, substitutions)
                }
                (TypeIDKind::Union(a), TypeIDKind::Union(b)) => {
                    match_members(&a.members, &b.members, substitutions)
                }
                (TypeIDKind::Function(a), TypeIDKind::Function(b)) => {
                    a.varidic == b.varidic
                        && a.params.len() == b.params.len()
                        && a.params
                            .iter()
                            .zip(&b.params)
                            .all(|(a, b)| match_pattern(&a.ty, &b.ty, substitutions))
                        && match_pattern(&a.ret_ty, &b.ret_ty, substitutions)
                }
                (TypeIDKind::Associated(a), TypeIDKind::Associated(b)) => {
                    match_pattern(&a.owner, &b.owner, substitutions)
                        && a.member.ident == b.member.ident
                        && a.member.template_spec.len() == b.member.template_spec.len()
                        && a.member
                            .template_spec
                            .iter()
                            .zip(&b.member.template_spec)
                            .all(|(a, b)| match_pattern(a, b, substitutions))
                        && match (&a.trait_name, &b.trait_name) {
                            (Some(a), Some(b)) => match_name(a, b, substitutions),
                            (None, None) => true,
                            _ => false,
                        }
                }
                _ => pattern == concrete,
            }
        }

        // Pattern matching is transactional: a candidate that only partially
        // matches must not leak bindings into the next candidate.
        let mut candidate = substitutions.clone();
        if match_pattern(pattern, concrete, &mut candidate) {
            *substitutions = candidate;
            true
        } else {
            false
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_every_type_id_kind_as_source() {
        let cases = [
            (TypeID::int_p(8), "i8"),
            (TypeID::uint_p(64), "u64"),
            (TypeID::isize_(), "isize"),
            (TypeID::usize_(), "usize"),
            (TypeID::float_p(32), "f32"),
            (TypeID::bool(), "bool"),
            (TypeID::void(), "void"),
            (TypeID::template("T".into()), "T"),
            (TypeID::self_(), "Self"),
            (TypeID::array(TypeID::int_p(16)), "[i16]"),
            (TypeID::pointer(TypeID::bool()), "*const bool"),
            (TypeID::mutable_pointer(TypeID::bool()), "*mut bool"),
            (TypeID::reference(TypeID::bool()), "&bool"),
            (TypeID::mutable_reference(TypeID::bool()), "&mut bool"),
            (
                TypeID::struct_t(vec![("value".into(), TypeID::int_p(32))]),
                "struct {value: i32}",
            ),
            (
                TypeID::union(vec![("value".into(), TypeID::float_p(64))]),
                "union {value: f64}",
            ),
        ];

        for (ty, expected) in cases {
            assert_eq!(ty.to_string(), expected);
        }
    }

    #[test]
    fn formats_nested_named_function_and_associated_types() {
        let mut vector = QualifiedName::from("collections::Vec");
        vector.v.last_mut().unwrap().template_spec = vec![TypeID::int_p(32)];
        let named = TypeID::named(vector);
        assert_eq!(named.to_string(), "collections::Vec<i32>");

        let function = TypeID::function(
            vec![
                Params {
                    name: Some("items".into()),
                    ty: TypeID::reference(named.clone()),
                },
                Params {
                    name: None,
                    ty: TypeID::usize_(),
                },
            ],
            TypeID::bool(),
            true,
        );
        assert_eq!(
            function.to_string(),
            "fn(items: &collections::Vec<i32>, usize, ...) -> bool"
        );

        assert_eq!(
            TypeID::associated(TypeID::self_(), "Item", None).to_string(),
            "Self::Item"
        );
        assert_eq!(
            TypeID::associated(
                named,
                "Output",
                Some(QualifiedName::from("core::traits::Add")),
            )
            .to_string(),
            "<collections::Vec<i32> as core::traits::Add>::Output"
        );
    }

    #[test]
    fn type_pattern_matches_repeated_template_bindings() {
        let pattern = TypeID::function(
            vec![TypeID::mutable_pointer(TypeID::template("T".into()))],
            TypeID::mutable_pointer(TypeID::template("T".into())),
            false,
        );
        let concrete = TypeID::function(
            vec![TypeID::mutable_pointer(TypeID::int_p(32))],
            TypeID::mutable_pointer(TypeID::int_p(32)),
            false,
        );
        let mut substitutions = HashMap::new();

        assert!(TypeID::match_type_pattern(
            &pattern,
            &concrete,
            &mut substitutions
        ));
        assert_eq!(substitutions["T"], TypeID::int_p(32));
    }

    #[test]
    fn failed_type_pattern_does_not_leak_substitutions() {
        let pattern = TypeID::function(
            vec![TypeID::template("T".into())],
            TypeID::template("T".into()),
            false,
        );
        let concrete = TypeID::function(vec![TypeID::int_p(32)], TypeID::uint_p(32), false);
        let mut substitutions = HashMap::from([("Existing".into(), TypeID::bool())]);

        assert!(!TypeID::match_type_pattern(
            &pattern,
            &concrete,
            &mut substitutions
        ));
        assert_eq!(
            substitutions,
            HashMap::from([("Existing".into(), TypeID::bool())])
        );
    }
}
