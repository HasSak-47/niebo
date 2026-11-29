use std::collections::HashMap;

use crate::{
    ast::{Definition, DefinitionKind},
    general::{
        naming::QualifiedName,
        types::{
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

#[derive(Default, Debug)]
pub struct TypeRegistry {
    pub types: HashMap<TypeID, TypeData>,
}

impl TypeRegistry {
    pub fn register_type(&mut self, id: TypeID, shape: TypeShape) {
        self.types.insert(id.clone(), TypeData::new(shape));
    }

    pub fn type_register_trait(
        &mut self,
        id: &TypeID,
        name: QualifiedName,
        defs: HashMap<QualifiedName, Definition>,
    ) {
        let ty = self.types.get_mut(id).unwrap();
        let mut trait_data = TraitData::default();
        for (name, def) in defs {
            match &def.kind {
                DefinitionKind::Type(ty_def) => match &ty_def.kind {
                    TypeKind::Alias(ty) => {
                        trait_data
                            .types
                            .insert(name.get(0).get_ident().clone(), (**ty).clone());
                    }
                    _ => unreachable!(),
                },
                DefinitionKind::FunctionDefinition(func_def) => {
                    use crate::general::types::typeid::TypeIDKind;
                    if let TypeIDKind::Function(func_ty) = func_def.decl.into_type().kind {
                        trait_data
                            .methods
                            .insert(name.get(0).get_ident().clone(), func_ty);
                    } else {
                        unreachable!()
                    }
                }
                _ => unreachable!(),
            }
        }

        ty.traits.insert(name, trait_data);
    }

    pub fn type_data(&self, id: &TypeID) -> TypeData {
        if let Some(ty_data) = self.types.get(id).clone() {
            let mut ty_data = ty_data.clone();
            // should probably cache this bullshit lmao
            if let Some(template_ty_data) = &self.types.get(&id.to_tempalte_like()) {
                for (trait_name, trait_defs) in &template_ty_data.traits {
                    ty_data
                        .traits
                        .insert(trait_name.clone(), trait_defs.clone());
                }
            }

            return ty_data;
        }
        if let Some(template_ty_data) = self.types.get(&id.to_tempalte_like()) {
            return template_ty_data.clone();
        }
        panic!("type data not found for: {id:?}");
    }
}
