use std::collections::HashMap;

use crate::{
    ast::{Definition, DefinitionKind, TraitImplementation, traits::Trait},
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{FunctionType, TypeID},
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
#[derive(Debug)]
pub struct GenericTrait {
    res: TemplateRes,
    trait_data: TraitData,
}

#[derive(Default, Debug)]
pub struct TypeRegistry {
    pub types: HashMap<TypeID, TypeData>,
    pub traits: HashMap<QualifiedName, Trait>,
    pub generic_impl: HashMap<TypeID, GenericTrait>,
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
            self.generic_impl.insert(
                trait_.target.clone(),
                GenericTrait {
                    res: trait_.templates.clone(),
                    trait_data,
                },
            );
        }
    }

    pub fn type_data(&self, id: &TypeID) -> TypeData {
        if let Some(ty_data) = self.types.get(id).clone() {
            let _ty_data = ty_data.clone();
            todo!("get template data");
        }
        todo!("get template data");
        // panic!("type data not found for: {id:?}");
    }
}
