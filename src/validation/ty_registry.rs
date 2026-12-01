use std::collections::{HashMap, HashSet};

use crate::{
    ast::{DefinitionKind, TraitImplementation, expressions::TraitCall, traits::Trait},
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{FunctionType, TypeID, TypeIDKind},
            typeshape::{TypeKind, TypeShape},
        },
    },
};

#[derive(Debug, Default, Clone)]
pub struct TraitData {
    pub methods: HashMap<String, FunctionType>,
    pub types: HashMap<String, TypeID>,
}

/**
bare bones type information, that only exists to make sure that the code is type safe
will be a pain in the ass later cuz I didn't take into account templates
 */
#[derive(Debug, Clone)]
pub struct TypeData {
    pub shape: TypeShape,
    pub methods: HashMap<String, FunctionType>,
    pub traits: HashMap<QualifiedName, TraitData>,
}

impl TypeData {
    pub fn new(shape: TypeShape) -> TypeData {
        return TypeData {
            shape,
            methods: HashMap::new(),
            traits: HashMap::new(),
        };
    }

    pub fn generate_int(prec: usize) -> TypeData {
        return TypeData::new(TypeShape::int_p(prec));
    }

    pub fn generate_uint(prec: usize) -> TypeData {
        return TypeData::new(TypeShape::uint_p(prec));
    }

    pub fn generate_float(prec: usize) -> TypeData {
        return TypeData::new(TypeShape::float_p(prec));
    }
}

/**
 * special bullshit case where the trait applies to a templated type
 * like extend<T> Foo<T> as Bar{}
 */
#[derive(Debug, Clone)]
pub struct GenericTrait {
    res: TemplateRes,
    trait_data: TraitData,
}

#[derive(Default, Debug)]
pub struct TypeRegistry {
    pub types: HashMap<TypeID, TypeData>,
    pub traits: HashMap<QualifiedName, Trait>,
    pub generic_impl: HashMap<TypeID, HashMap<QualifiedName, GenericTrait>>,
}

impl TypeRegistry {
    pub fn register_type(&mut self, id: TypeID, shape: TypeShape) {
        self.types.insert(id.clone(), TypeData::new(shape));
    }

    pub fn type_register_trait(&mut self, trait_: &TraitImplementation) {
        let mut trait_data = TraitData::default();
        for def in &trait_.definitions {
            match &def.kind {
                DefinitionKind::Type(ty_def) => match &ty_def.kind {
                    TypeKind::Alias(ty) => {
                        trait_data
                            .types
                            .insert(def.name.get(0).get_ident().clone(), (**ty).clone());
                    }
                    _ => unreachable!(),
                },
                DefinitionKind::FunctionDefinition(func_def) => {
                    use crate::general::types::typeid::TypeIDKind;
                    if let TypeIDKind::Function(func_ty) = func_def.decl.into_type().kind {
                        trait_data
                            .methods
                            .insert(def.name.get(0).get_ident().clone(), func_ty);
                    } else {
                        unreachable!()
                    }
                }
                _ => unreachable!(),
            }
        }
        if !trait_.target.is_template_like() {
            let ty = self.types.get_mut(&trait_.target).unwrap();
            ty.traits.insert(trait_.trait_path.clone(), trait_data);
        } else {
            self.generic_impl
                .entry(trait_.target.clone())
                .or_default()
                .insert(
                    trait_.trait_path.clone(),
                    GenericTrait {
                        res: trait_.templates.clone(),
                        trait_data,
                    },
                );
        }
    }

    pub fn determine_type_of_trait_call(&self, call: &mut TraitCall) {
        if call.self_ != TypeID::self_() {
            return;
        }
        println!("call: {}::{}", call.trait_name, call.method);
        for param in &call.params {
            println!("{}", param.ret_ty.clone().unwrap());
        }

        for (ty, data) in &self.types {
            let impl_data = if let Some(t) = data.traits.get(&call.trait_name) {
                t
            } else {
                continue;
            };
            let trait_ = self.traits.get(&call.trait_name).unwrap();
            let trait_method = match trait_.functions[&call.method]
                .into_type()
                .substitute_self(&ty)
                .kind
            {
                TypeIDKind::Function(func) => func,
                _ => unreachable!(),
            };
            let impl_method = impl_data.methods[&call.method].clone();
            if impl_method.params != trait_method.params {
                println!("{:?}", impl_method.params);
                println!("{:?}", trait_method.params);
                println!("");
                continue;
            }
            let mut found = true;
            for (param, exp) in impl_method.params.iter().zip(&call.params) {
                if param.ty != *exp.ret_ty.as_ref().unwrap() {
                    found = false;
                    break;
                }
            }

            if !found {
                continue;
            }
            call.self_ = ty.clone();
            return;
        }
        panic!("could not find type of trait call: {call:?}");
    }

    pub fn type_data(&self, id: &TypeID) -> TypeData {
        let mut result = self.types.get(id).cloned();

        for (pattern, implementations) in &self.generic_impl {
            let mut substitutions = HashMap::new();
            if !match_type_pattern(pattern, id, &mut substitutions) {
                continue;
            }

            for (trait_name, implementation) in implementations {
                if !self.restrictions_are_satisfied(
                    &implementation.res,
                    &substitutions,
                    &mut HashSet::new(),
                ) {
                    continue;
                }
                result
                    .get_or_insert_with(|| TypeData::new(TypeShape::template(Vec::new())))
                    .traits
                    .insert(
                        trait_name.clone(),
                        substitute_trait_data(&implementation.trait_data, &substitutions),
                    );
            }
        }

        result.unwrap_or_else(|| panic!("type data not found for: {id:?}"))
    }

    fn restrictions_are_satisfied(
        &self,
        restrictions: &TemplateRes,
        substitutions: &HashMap<String, TypeID>,
        visiting: &mut HashSet<(TypeID, QualifiedName)>,
    ) -> bool {
        restrictions.restricted.iter().all(|restriction| {
            let Some(ty) = substitutions.get(&restriction.name) else {
                return false;
            };
            if restriction.restrictions.is_empty() {
                return true;
            }
            restriction
                .restrictions
                .iter()
                .all(|required| self.type_implements_trait(ty, required, visiting))
        })
    }

    fn type_implements_trait(
        &self,
        id: &TypeID,
        trait_name: &QualifiedName,
        visiting: &mut HashSet<(TypeID, QualifiedName)>,
    ) -> bool {
        if self
            .types
            .get(id)
            .is_some_and(|data| data.traits.contains_key(trait_name))
        {
            return true;
        }

        let key = (id.clone(), trait_name.clone());
        if !visiting.insert(key.clone()) {
            return false;
        }

        let implemented = self.generic_impl.iter().any(|(pattern, implementations)| {
            let Some(implementation) = implementations.get(trait_name) else {
                return false;
            };
            let mut substitutions = HashMap::new();
            match_type_pattern(pattern, id, &mut substitutions)
                && self.restrictions_are_satisfied(&implementation.res, &substitutions, visiting)
        });

        visiting.remove(&key);
        implemented
    }
}

fn substitute_trait_data(data: &TraitData, substitutions: &HashMap<String, TypeID>) -> TraitData {
    TraitData {
        methods: data
            .methods
            .iter()
            .map(|(name, function)| {
                let ty = TypeID {
                    kind: crate::general::types::typeid::TypeIDKind::Function(function.clone()),
                }
                .substitute_templates(substitutions);
                let crate::general::types::typeid::TypeIDKind::Function(function) = ty.kind else {
                    unreachable!()
                };
                (name.clone(), function)
            })
            .collect(),
        types: data
            .types
            .iter()
            .map(|(name, ty)| (name.clone(), ty.substitute_templates(substitutions)))
            .collect(),
    }
}

fn match_type_pattern(
    pattern: &TypeID,
    concrete: &TypeID,
    substitutions: &mut HashMap<String, TypeID>,
) -> bool {
    use crate::general::types::typeid::TypeIDKind;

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
            match_type_pattern(a, b, substitutions)
        }
        (TypeIDKind::Named(a), TypeIDKind::Named(b)) => {
            a.v.len() == b.v.len()
                && a.v.iter().zip(&b.v).all(|(a, b)| {
                    a.ident == b.ident
                        && a.template_spec.len() == b.template_spec.len()
                        && a.template_spec.iter().zip(&b.template_spec).all(
                            |(pattern, concrete)| {
                                match_type_pattern(pattern, concrete, substitutions)
                            },
                        )
                })
        }
        _ => pattern == concrete,
    }
}
