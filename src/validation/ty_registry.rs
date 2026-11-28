use std::collections::HashMap;

use crate::{
    ast::Definition,
    general::{
        naming::QualifiedName,
        types::{
            typeid::{FunctionType, TypeID},
            typeshape::TypeShape,
        },
    },
};

/**
bare bones type information, that only exists to make sure that the code is type safe
will be a pain in the ass later cuz I didn't take into account templates
 */
#[derive(Debug, Clone)]
pub struct TypeData {
    pub shape: TypeShape,
    pub methods: HashMap<String, FunctionType>,
    // WARN: god is dead
    pub traits: HashMap<QualifiedName, HashMap<QualifiedName, Definition>>,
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
        name: QualifiedName,
        defs: HashMap<QualifiedName, Definition>,
    ) {
        self.traits.insert(name, defs);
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
        self.types.get_mut(id).unwrap().register_trait(name, defs);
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
