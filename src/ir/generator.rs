use crate::{
    ast::project::Project,
    validation::{Scope, ty_registry::TypeRegistry},
};

pub struct IRGenerator {
    pub ty_registry: TypeRegistry,
    pub scope: Scope,
    pub project: Project,
}
