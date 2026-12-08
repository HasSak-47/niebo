use std::collections::{HashMap, HashSet};

use crate::{
    ast::{Attribute, DefinitionKind, TraitImplementation, expressions::TraitCall, traits::Trait},
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{FunctionType, TypeID, TypeIDKind},
            typeshape::{TypeKind, TypeShape},
        },
    },
};

#[derive(Debug, Clone)]
pub struct FunctionData {
    pub ty: FunctionType,
    pub attr: Vec<Attribute>,
}

#[derive(Debug, Default, Clone)]
pub struct ImplData {
    pub pattern: QualifiedName,
    pub restrictions: TemplateRes,
    pub methods: HashMap<String, FunctionData>,
    pub types: HashMap<String, TypeID>,
}

#[derive(Debug, Default, Clone)]
pub struct ImplRegistry {
    /// god is dead
    /// - base interface name ->
    ///     - implementation pattern ->
    ///         - restrictions
    ///         - methods
    ///         - types
    pub traits: HashMap<QualifiedName, HashMap<QualifiedName, ImplData>>,
}

impl ImplRegistry {
    pub fn impls_trait(&self, name: &QualifiedName) -> bool {
        self.traits.contains_key(name)
    }

    pub fn impl_trait(&mut self, name: &QualifiedName, data: ImplData) {
        let name = trait_declaration_name(name);
        let pattern = data.pattern.clone();
        if let Some(imp) = self.traits.get_mut(&name) {
            if imp.contains_key(&pattern) {
                panic!(
                    "trying to register the same implementation pattern twice: {:#?}",
                    &imp[&pattern]
                )
            }

            imp.insert(pattern, data);
        } else {
            self.traits
                .insert(name, HashMap::from_iter([(pattern, data)]));
        }
    }

    pub fn impls(&self, name: &QualifiedName) -> impl Iterator<Item = &ImplData> {
        self.traits
            .get(name)
            .into_iter()
            .flat_map(|map| map.values())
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
    pub impl_registry: ImplRegistry,
}

impl TypeData {
    pub fn new(shape: TypeShape) -> TypeData {
        return TypeData {
            shape,
            methods: HashMap::new(),
            impl_registry: ImplRegistry::default(),
        };
    }

    pub fn trait_data(&self, name: &QualifiedName) -> Option<&ImplData> {
        self.impl_registry
            .traits
            .get(&trait_declaration_name(name))?
            .get(name)
    }

    pub fn register_trait(&mut self, trait_: QualifiedName, data: ImplData) {
        self.impl_registry.impl_trait(&trait_, data)
    }

    pub fn get_candidates(&self, name: &QualifiedName) -> impl Iterator<Item = &ImplData> {
        self.impl_registry.impls(name)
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

#[derive(Default, Debug)]
pub struct TypeRegistry {
    pub types: HashMap<TypeID, TypeData>,
    pub traits: HashMap<QualifiedName, Trait>,
    pub generic_impl: HashMap<TypeID, ImplRegistry>,
}

impl TypeRegistry {
    pub fn register_type(&mut self, id: TypeID, shape: TypeShape) {
        self.types.insert(id.clone(), TypeData::new(shape));
    }

    pub fn type_trait_impl(&mut self, trait_: &TraitImplementation) {
        let mut trait_data = ImplData::default();
        trait_data.pattern = trait_.trait_path.clone();
        trait_data.restrictions = trait_.templates.clone();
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
                        trait_data.methods.insert(
                            def.name.get(0).get_ident().clone(),
                            FunctionData {
                                ty: func_ty,
                                attr: func_def.decl.attributes.clone(),
                            },
                        );
                    } else {
                        unreachable!()
                    }
                }
                _ => unreachable!(),
            }
        }
        // register trait in impl_registry
        if !trait_.target.is_template_like() {
            let ty = self.types.get_mut(&trait_.target).unwrap();
            ty.register_trait(trait_.trait_path.clone(), trait_data);
        } else {
            let generic_ty = self.generic_impl.entry(trait_.target.clone()).or_default();
            let name = trait_declaration_name(&trait_.trait_path);
            generic_ty.impl_trait(&name, trait_data);
        }
    }

    pub fn determine_type_of_trait_call(&self, call: &mut TraitCall) {
        if call.self_ != TypeID::self_() {
            return;
        }
        if !self.determine_type_of_trait_non_template_call(call) {
            if !self.determine_type_of_trait_template_call(call) {
                panic!("fuck! : {call:?}");
            }
        }
    }

    fn determine_type_of_trait_template_call(&self, call: &mut TraitCall) -> bool {
        if call.self_ != TypeID::self_() {
            return true;
        }
        let dec_name = trait_declaration_name(&call.trait_name);
        // println!("searching template for: {dec_name}");
        let candidates = self
            .generic_impl
            .iter()
            .filter(|(_, impl_reg)| impl_reg.impls_trait(&dec_name))
            .map(|(a, b)| (a, &b.traits[&dec_name]));

        for (id, t_impl) in candidates {
            // println!("candidate: {id}");
            'candidate: for (name, trait_data) in t_impl {
                let method = &trait_data.methods[&call.method];
                let mut substitutions = HashMap::new();
                for (call_param, impl_param) in call.params.iter().zip(&method.ty.params) {
                    let cparam = call_param.ret_ty.as_ref().unwrap();
                    let iparam = &impl_param.ty;

                    if !TypeID::match_type_pattern(iparam, cparam, &mut substitutions) {
                        // println!("failed subsitution failed:");
                        // println!("A: {iparam}");
                        // println!("B: {cparam} {}", call_param);
                        // println!("SUBSTITUTIONS: {substitutions:?}");
                        // println!("METHOD: {method:?}");
                        // println!("");
                        continue 'candidate;
                    }
                }
                // println!("found!");
                call.self_ = id.substitute_templates(&substitutions);
                call.trait_name = substitute_trait_name(name, &substitutions);

                return true;
            }
        }

        return false;
    }

    fn determine_type_of_trait_non_template_call(&self, call: &mut TraitCall) -> bool {
        if call.self_ != TypeID::self_() {
            return true;
        }
        // println!("searching for non template {}", call.trait_name);
        for (ty, data) in &self.types {
            // println!("type: {ty}");
            let declaration_name = trait_declaration_name(&call.trait_name);
            let trait_ = self.traits.get(&declaration_name).unwrap();
            let candidates = data
                .get_candidates(&declaration_name)
                .map(|k| (&k.pattern, k));

            for (specialization, impl_data) in candidates {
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
                let Some(impl_method) = impl_data.methods.get(&call.method).cloned() else {
                    // println!( "\tdiscarded: could not find impl_method for: {}", call.method);
                    continue;
                };
                if impl_method.ty.params != trait_method.params {
                    // println!( "\t\tdiscarded: trait method params & impl method params do not match");
                    // println!("\t\t\timpl: {:?}", impl_method.params);
                    // println!("\t\t\ttrait: {:?}", trait_method.params);

                    // println!("\t\t\timpl: {:?}", impl_method.ret_ty);
                    // println!("\t\t\ttrait: {:?}", trait_method.ret_ty);
                    continue;
                }
                let mut found = true;
                for (param, exp) in impl_method.ty.params.iter().zip(&call.params) {
                    let ret_ty = exp.ret_ty.as_ref().unwrap();
                    if param.ty != *ret_ty {
                        found = false;
                        // println!( "\t\tdiscarded: impl method params & call method params do not match");
                        // println!("\t\t\timpl: {}", param.ty);
                        // println!("\t\t\tcall: {}", ret_ty);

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
        return false;
    }

    pub fn type_data(&self, id: &TypeID) -> TypeData {
        let mut result = self.types.get(id).cloned();

        for (pattern, implementations) in &self.generic_impl {
            let mut substitutions = HashMap::new();
            if !TypeID::match_type_pattern(pattern, id, &mut substitutions) {
                continue;
            }

            for implementation in implementations
                .traits
                .values()
                .flat_map(|patterns| patterns.values())
            {
                if !self.restrictions_are_satisfied(
                    &implementation.restrictions,
                    &substitutions,
                    &mut HashSet::new(),
                ) {
                    continue;
                }
                let pattern = substitute_trait_name(&implementation.pattern, &substitutions);
                let mut implementation = substitute_trait_data(implementation, &substitutions);
                implementation.pattern = pattern.clone();
                result
                    .get_or_insert_with(|| TypeData::new(TypeShape::template(Vec::new())))
                    .register_trait(pattern, implementation);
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
                .all(|required| self.type_data(ty).impl_registry.impls_trait(required))
        })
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

fn substitute_trait_data(data: &ImplData, substitutions: &HashMap<String, TypeID>) -> ImplData {
    ImplData {
        methods: data
            .methods
            .iter()
            .map(|(name, function)| {
                let ty = TypeID {
                    kind: crate::general::types::typeid::TypeIDKind::Function(function.ty.clone()),
                }
                .substitute_templates(substitutions);
                let crate::general::types::typeid::TypeIDKind::Function(func) = ty.kind else {
                    unreachable!()
                };
                (
                    name.clone(),
                    FunctionData {
                        ty: func,
                        attr: function.attr.clone(),
                    },
                )
            })
            .collect(),
        types: data
            .types
            .iter()
            .map(|(name, ty)| (name.clone(), ty.substitute_templates(substitutions)))
            .collect(),
        pattern: data.pattern.clone(),
        restrictions: data.restrictions.clone(),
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

        data.register_trait(
            add_i32.clone(),
            ImplData {
                pattern: add_i32.clone(),
                ..Default::default()
            },
        );
        data.register_trait(
            add_u32.clone(),
            ImplData {
                pattern: add_u32.clone(),
                ..Default::default()
            },
        );

        assert!(data.trait_data(&add_i32).is_some());
        assert!(data.trait_data(&add_u32).is_some());
        assert_eq!(
            data.impl_registry.traits[&QualifiedName::from("Add")].len(),
            2
        );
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
