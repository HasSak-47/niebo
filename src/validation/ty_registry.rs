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

#[derive(Debug, Clone)]
pub enum ImplData {
    Restricted(HashMap<TemplateRes, TraitData>),
    Unrestricted(TraitData),
}

impl ImplData {
    pub fn implementations(&self) -> Box<dyn Iterator<Item = &TraitData> + '_> {
        match self {
            Self::Restricted(implementations) => Box::new(implementations.values()),
            Self::Unrestricted(data) => Box::new(std::iter::once(data)),
        }
    }

    pub fn single(&self) -> Option<&TraitData> {
        let mut implementations = self.implementations();
        let data = implementations.next()?;
        implementations.next().is_none().then_some(data)
    }
}

/**
bare bones type information, that only exists to make sure that the code is type safe
will be a pain in the ass later cuz I didn't take into account templates
 */
#[derive(Debug, Clone)]
pub struct TypeData {
    pub shape: TypeShape,
    pub methods: HashMap<String, FunctionType>,
    pub traits: HashMap<QualifiedName, ImplData>,
}

impl TypeData {
    pub fn new(shape: TypeShape) -> TypeData {
        return TypeData {
            shape,
            methods: HashMap::new(),
            traits: HashMap::new(),
        };
    }

    pub fn register_trait(
        &mut self,
        trait_: QualifiedName,
        data: TraitData,
        res: Option<TemplateRes>,
    ) {
        match res {
            Some(res) => match self.traits.entry(trait_) {
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(ImplData::Restricted(HashMap::from([(res, data)])));
                }
                std::collections::hash_map::Entry::Occupied(mut entry) => {
                    let ImplData::Restricted(implementations) = entry.get_mut() else {
                        panic!("cannot mix restricted and unrestricted trait implementations")
                    };
                    implementations.insert(res, data);
                }
            },
            None => {
                self.traits.insert(trait_, ImplData::Unrestricted(data));
            }
        }
    }

    pub fn trait_data(&self, trait_: &QualifiedName) -> Option<&TraitData> {
        self.traits.get(trait_)?.single()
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

    pub fn type_trait_impl(&mut self, trait_: &TraitImplementation) {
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
            ty.register_trait(
                trait_.trait_path.clone(),
                trait_data,
                if trait_.templates.is_empty() {
                    None
                } else {
                    Some(trait_.templates.clone())
                },
            );
        } else {
            self.generic_impl
                .entry(trait_.target.clone())
                .or_default()
                .insert(
                    trait_declaration_name(&trait_.trait_path),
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
        println!("self: {}", call.self_);
        if !self.determine_type_of_trait_non_template_call(call) {
            if !self.determine_type_of_trait_template_call(call) {
                panic!("fuck");
            }
        }
    }

    fn determine_type_of_trait_template_call(&self, call: &mut TraitCall) -> bool {
        if call.self_ != TypeID::self_() {
            return true;
        }
        let dec_name = trait_declaration_name(&call.trait_name);
        println!("searching for: {dec_name}");
        let candidates = self
            .generic_impl
            .iter()
            .filter(|(_, traits)| traits.contains_key(&dec_name))
            .map(|(a, b)| (a, &b[&call.trait_name]));

        'candidate_search: for (id, t_impl) in candidates {
            let method = &t_impl.trait_data.methods[&call.method];
            let mut substitutions = HashMap::new();
            for (call_param, impl_param) in call.params.iter().zip(&method.params) {
                let cparam = call_param.ret_ty.as_ref().unwrap();
                let iparam = &impl_param.ty;

                if !TypeID::match_type_pattern(iparam, cparam, &mut substitutions) {
                    println!("failed subsitution failed:");
                    println!("ID: {id}");
                    println!("A: {iparam}");
                    println!("B: {cparam}");
                    println!("SUBSTITUTIONS: {substitutions:?}");
                    println!("METHOD: {method:?}");
                    println!("");
                    continue 'candidate_search;
                }
            }
        }

        return false;
    }

    fn determine_type_of_trait_non_template_call(&self, call: &mut TraitCall) -> bool {
        if call.self_ != TypeID::self_() {
            return true;
        }
        println!("{}", call.trait_name);
        for (ty, data) in &self.types {
            let declaration_name = trait_declaration_name(&call.trait_name);
            let trait_ = self.traits.get(&declaration_name).unwrap();
            let candidates = data
                .traits
                .iter()
                .filter(|(name, _)| trait_declaration_name(name) == declaration_name);
            for (specialization, implementations) in candidates {
                let spec = trait_specialization_substitutions(trait_, specialization);
                let trait_method = match trait_.functions[&call.method]
                    .into_type()
                    .substitute_templates(&spec)
                    .substitute_self(&ty)
                    .kind
                {
                    TypeIDKind::Function(func) => func,
                    _ => unreachable!(),
                };
                for impl_data in implementations.implementations() {
                    let Some(impl_method) = impl_data.methods.get(&call.method).cloned() else {
                        println!(
                            "\tdiscarded: could not find impl_method for: {}",
                            call.method
                        );
                        continue;
                    };
                    if impl_method.params != trait_method.params {
                        println!(
                            "\t\tdiscarded: trait method params & impl method params do not match"
                        );
                        println!("\t\t\timpl: {:?}", impl_method.params);
                        println!("\t\t\ttrait: {:?}", trait_method.params);

                        println!("\t\t\timpl: {:?}", impl_method.ret_ty);
                        println!("\t\t\ttrait: {:?}", trait_method.ret_ty);
                        continue;
                    }
                    let mut found = true;
                    for (param, exp) in impl_method.params.iter().zip(&call.params) {
                        let ret_ty = exp.ret_ty.as_ref().unwrap();
                        if param.ty != *ret_ty {
                            found = false;
                            println!(
                                "\t\tdiscarded: impl method params & call method params do not match"
                            );
                            println!("\t\t\timpl: {}", param.ty);
                            println!("\t\t\tcall: {}", ret_ty);

                            break;
                        }
                    }

                    if !found {
                        continue;
                    }
                    call.self_ = ty.clone();
                    call.trait_name = specialization.clone();
                    return true;
                }
            }
        }
        return false;
    }

    pub fn type_data(&self, id: &TypeID) -> TypeData {
        let mut result = self.types.get(id).cloned();

        for (pattern, implementations) in &self.generic_impl {
            let mut substitutions = HashMap::new();
            if !TypeID::match_type_pattern(pattern, id, &mut substitutions) {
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
                    .register_trait(
                        substitute_trait_name(trait_name, &substitutions),
                        substitute_trait_data(&implementation.trait_data, &substitutions),
                        None,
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
        if self.types.get(id).is_some_and(|data| {
            data.traits.iter().any(|(pattern, implementations)| {
                let mut substitutions = HashMap::new();
                if !match_trait_pattern(pattern, trait_name, &mut substitutions) {
                    return false;
                }
                match implementations {
                    ImplData::Unrestricted(_) => true,
                    ImplData::Restricted(implementations) => implementations
                        .keys()
                        .any(|res| self.restrictions_are_satisfied(res, &substitutions, visiting)),
                }
            })
        }) {
            return true;
        }

        let key = (id.clone(), trait_name.clone());
        if !visiting.insert(key.clone()) {
            return false;
        }

        let implemented = self.generic_impl.iter().any(|(pattern, implementations)| {
            let mut substitutions = HashMap::new();
            if !TypeID::match_type_pattern(pattern, id, &mut substitutions) {
                return false;
            }
            implementations
                .iter()
                .any(|(trait_pattern, implementation)| {
                    let mut substitutions = substitutions.clone();
                    match_trait_pattern(trait_pattern, trait_name, &mut substitutions)
                        && self.restrictions_are_satisfied(
                            &implementation.res,
                            &substitutions,
                            visiting,
                        )
                })
        });

        visiting.remove(&key);
        implemented
    }
}

fn match_trait_pattern(
    pattern: &QualifiedName,
    concrete: &QualifiedName,
    substitutions: &mut HashMap<String, TypeID>,
) -> bool {
    TypeID::match_type_pattern(
        &TypeID::named(pattern.clone()),
        &TypeID::named(concrete.clone()),
        substitutions,
    )
}

fn substitute_trait_name(
    name: &QualifiedName,
    substitutions: &HashMap<String, TypeID>,
) -> QualifiedName {
    let TypeIDKind::Named(name) = TypeID::named(name.clone())
        .substitute_templates(substitutions)
        .kind
    else {
        unreachable!()
    };
    name
}

/*
map Foo<Bar, Baz> and Foo<T, U> to <T: Bar, U: Baz>
 */
fn trait_specialization_substitutions(
    declaration: &Trait,
    specialization: &QualifiedName,
) -> HashMap<String, TypeID> {
    let arguments = specialization
        .last()
        .map(|segment| segment.template_spec.as_slice())
        .unwrap_or_default();
    declaration
        .template
        .restricted
        .iter()
        .zip(arguments)
        .map(|(parameter, argument)| (parameter.name.clone(), argument.clone()))
        .collect()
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

pub fn trait_declaration_name(path: &QualifiedName) -> QualifiedName {
    let mut declaration = path.clone();
    for segment in &mut declaration.v {
        segment.template_spec.clear();
    }
    declaration
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specialized_trait(name: &str, argument: TypeID) -> QualifiedName {
        let mut name = QualifiedName::from(name);
        name.v.last_mut().unwrap().template_spec.push(argument);
        name
    }

    #[test]
    fn type_data_keeps_distinct_trait_specializations() {
        let mut data = TypeData::new(TypeShape::int_p(32));
        let add_i32 = specialized_trait("Add", TypeID::int_p(32));
        let add_u32 = specialized_trait("Add", TypeID::uint_p(32));

        data.register_trait(add_i32.clone(), TraitData::default(), None);
        data.register_trait(add_u32.clone(), TraitData::default(), None);

        assert!(data.trait_data(&add_i32).is_some());
        assert!(data.trait_data(&add_u32).is_some());
        assert_eq!(data.traits.len(), 2);
    }

    #[test]
    fn trait_pattern_deduces_specialization_arguments() {
        let pattern = specialized_trait("Add", TypeID::template("T".into()));
        let concrete = specialized_trait("Add", TypeID::uint_p(32));
        let mut substitutions = HashMap::new();

        assert!(match_trait_pattern(&pattern, &concrete, &mut substitutions));
        assert_eq!(substitutions["T"], TypeID::uint_p(32));
    }
}
