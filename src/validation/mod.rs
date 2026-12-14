pub mod clib;
pub mod expression;
pub mod ty_registry;

use std::collections::HashMap;

use crate::{
    ast::{
        Definition, DefinitionKind, Variable,
        expressions::{
            Expression, ExpressionKind, ValueKind, call::Call, intrinsic::IntrinsicKind,
        },
        function::{FunctionC, FunctionDeclaration},
        module::Module,
        project::Project,
    },
    compile_unit::CompileUnit,
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{AssociatedTypeID, TypeID, TypeIDKind},
            typeshape::{TypeKind, TypeShape},
        },
    },
    validation::{clib::CCache, ty_registry::*},
};

#[derive(Debug)]
pub enum SymbolKind {
    Function(FunctionDeclaration),
    FunctionC(FunctionC),
    Variable(Variable),
}

#[derive(Debug)]
pub struct GlobalSymbol {
    ty: TypeID,
    kind: SymbolKind,
}

#[derive(Debug)]
pub struct LocalSymbol {
    ty: TypeID,
    mutable: bool,
}

/**
 * probably should also handle traits :p
 */
#[derive(Default, Debug)]
pub struct Scope {
    global: HashMap<QualifiedName, GlobalSymbol>,
    local: Vec<HashMap<QualifiedName, LocalSymbol>>,
}

impl Scope {
    pub fn get_symbol_ty(&self, name: &QualifiedName) -> anyhow::Result<TypeID> {
        for scope in self.local.iter().rev() {
            if scope.contains_key(name) {
                return Ok(scope.get(name).unwrap().ty.clone());
            }
        }

        if self.global.contains_key(name) {
            return Ok(self.global.get(name).unwrap().ty.clone());
        }

        anyhow::bail!("failed to find symbol: {name}\n{self:?}");
    }

    pub fn register_c_function(&mut self, name: &QualifiedName, func: &FunctionC) {
        self.global.insert(
            name.clone(),
            GlobalSymbol {
                ty: func.into_type(),
                kind: SymbolKind::FunctionC(func.clone()),
            },
        );
    }

    pub fn register_function(&mut self, name: &QualifiedName, func: &FunctionDeclaration) {
        self.global.insert(
            name.clone(),
            GlobalSymbol {
                ty: func.into_type(),
                kind: SymbolKind::Function(func.clone()),
            },
        );
    }

    pub fn register_local(&mut self, name: &QualifiedName, ty: TypeID) {
        self.local
            .last_mut()
            .unwrap()
            .insert(name.clone(), LocalSymbol { ty, mutable: true });
        // I love treating everything as mutable and ignoring consts
        // it's going to be a fucking pain later
    }

    pub fn get_niebo_function(&self, name: &QualifiedName) -> Option<&FunctionDeclaration> {
        match self.global.get(name) {
            Some(GlobalSymbol {
                kind: SymbolKind::Function(f),
                ..
            }) => Some(&f),
            _ => None,
        }
    }

    /// Return the C functions imported from headers.  These declarations live
    /// in the validator scope (the header cache does not add them to the AST
    /// module), so the IR generator needs an explicit way to carry them into
    /// the generated module.
    pub fn c_functions(&self) -> Vec<(QualifiedName, FunctionC)> {
        self.global
            .iter()
            .filter_map(|(name, symbol)| match &symbol.kind {
                SymbolKind::FunctionC(function) => Some((name.clone(), function.clone())),
                _ => None,
            })
            .collect()
    }

    pub fn push_scope(&mut self) {
        self.local.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.local.pop();
    }
}

/*
 * NOTE: shit ass should be just be in the scope
 * but probably should change stuff and too lazy to do that!
 */
#[derive(Default, Debug)]
pub struct TemplateScope {
    scope: Vec<TemplateRes>,
}

impl TemplateScope {
    pub fn contains(&self, ident: &str) -> bool {
        self.scope.iter().rev().any(|scope| {
            scope
                .restricted
                .iter()
                .any(|restriction| restriction.name == ident)
        })
    }

    pub fn get_restriction(&self, ident: &String) -> &Vec<QualifiedName> {
        for scope in self.scope.iter().rev() {
            for res in &scope.restricted {
                if res.name == *ident {
                    return &res.restrictions;
                }
            }
        }
        panic!("{ident} not found in template scope");
    }

    pub fn push_scope(&mut self, template: TemplateRes) {
        self.scope.push(template);
    }
    pub fn pop_scope(&mut self) {
        self.scope.pop();
    }
}

#[derive(Default, Debug)]
pub struct Validator {
    ty_registry: TypeRegistry,
    templ_scope: TemplateScope,
    scope: Scope,
    current_namespace: QualifiedName,
    current_imports: Vec<QualifiedName>,
    self_: Option<TypeID>,
}

impl Validator {
    fn resolve_symbol_name(&self, name: &QualifiedName) -> anyhow::Result<QualifiedName> {
        if self.scope.get_symbol_ty(name).is_ok() {
            return Ok(name.clone());
        }

        let mut namespace = self.current_namespace.clone();
        loop {
            let mut candidate = namespace.clone();
            candidate.v.extend(name.v.iter().cloned());
            if self.scope.get_symbol_ty(&candidate).is_ok() {
                return Ok(candidate);
            }
            if namespace.len() == 0 {
                break;
            }
            namespace.pop();
        }

        let matches: Vec<_> = self
            .current_imports
            .iter()
            .filter(|import| import.last() == name.last())
            .filter(|import| self.scope.get_symbol_ty(import).is_ok())
            .cloned()
            .collect();
        match matches.as_slice() {
            [resolved] => Ok(resolved.clone()),
            _ => anyhow::bail!(
                "cannot resolve symbol `{name}` from namespace `{}`",
                self.current_namespace
            ),
        }
    }

    fn resolve_type_name(&self, name: &QualifiedName) -> anyhow::Result<QualifiedName> {
        if self
            .ty_registry
            .types
            .contains_key(&TypeID::named(name.clone()))
        {
            return Ok(name.clone());
        }

        let mut namespace = self.current_namespace.clone();
        loop {
            let mut candidate = namespace.clone();
            candidate.v.extend(name.v.iter().cloned());
            if self
                .ty_registry
                .types
                .contains_key(&TypeID::named(candidate.clone()))
            {
                return Ok(candidate);
            }
            if namespace.len() == 0 {
                break;
            }
            namespace.pop();
        }

        let matches: Vec<_> = self
            .current_imports
            .iter()
            .filter(|import| import.last() == name.last())
            .cloned()
            .collect();
        match matches.as_slice() {
            [resolved]
                if self
                    .ty_registry
                    .types
                    .contains_key(&TypeID::named(resolved.clone())) =>
            {
                Ok(resolved.clone())
            }
            [] => anyhow::bail!(
                "cannot resolve type `{name}` from namespace `{}`",
                self.current_namespace
            ),
            _ => anyhow::bail!("ambiguous imported type `{name}`"),
        }
    }

    fn resolve_associated_type_id(&self, ty: &AssociatedTypeID) -> anyhow::Result<TypeID> {
        if *ty.owner == TypeID::self_() && self.self_.is_none() {
            return Ok(TypeID::associated(
                ty.owner.as_ref().clone(),
                ty.member.clone(),
                ty.trait_name.clone(),
            ));
        }
        let owner = if *ty.owner == TypeID::self_() && self.self_.is_some() {
            self.self_.clone().unwrap()
        } else {
            ty.owner.as_ref().clone()
        };
        match &ty.trait_name {
            Some(trait_name) => {
                let data = self.ty_registry.type_data(&owner);
                Ok(data
                    .trait_data(trait_name)
                    .unwrap_or_else(|| {
                        panic!("ambiguous or missing trait implementation: {trait_name}")
                    })
                    .types[&ty.member.ident]
                    .clone())
            }
            // should this be even reachable
            // who knows fucker
            None => {
                unreachable!()
            }
        }
    }

    fn resolve_type_id(&self, ty: &mut TypeID) -> anyhow::Result<()> {
        match &mut ty.kind {
            TypeIDKind::Named(name)
                if name.len() == 1 && self.templ_scope.contains(&name.get(0).ident) =>
            {
                *ty = TypeID::template(name.get(0).ident.clone());
            }
            TypeIDKind::Named(name) => {
                for segment in &mut name.v {
                    for argument in &mut segment.template_spec {
                        self.resolve_type_id(argument)?;
                    }
                }

                let mut declaration_name = name.clone();
                for segment in &mut declaration_name.v {
                    segment.template_spec.clear();
                }
                let mut resolved = self.resolve_type_name(&declaration_name)?;

                // Imported names may add namespace segments. Type arguments belong
                // to the type segment, which is the final segment in both paths.
                if let (Some(source), Some(target)) = (name.last(), resolved.v.last_mut()) {
                    target.template_spec = source.template_spec.clone();
                }
                *name = resolved;
            }
            TypeIDKind::Array(inner)
            | TypeIDKind::Pointer(inner)
            | TypeIDKind::MutablePointer(inner)
            | TypeIDKind::Reference(inner)
            | TypeIDKind::MutableReference(inner) => self.resolve_type_id(inner)?,
            TypeIDKind::Struct(data) => {
                for (_, member) in &mut data.members {
                    self.resolve_type_id(member)?;
                }
            }
            TypeIDKind::Union(data) => {
                for (_, member) in &mut data.members {
                    self.resolve_type_id(member)?;
                }
            }
            TypeIDKind::Associated(associated) => {
                self.resolve_type_id(&mut associated.owner)?;
                for argument in &mut associated.member.template_spec {
                    self.resolve_type_id(argument)?;
                }
                *ty = self.resolve_associated_type_id(associated)?;
            }
            TypeIDKind::SelfT if self.self_.is_some() => {
                *ty = self.self_.clone().unwrap();
            }
            TypeIDKind::Template(_) => {}
            _ => {}
        }
        Ok(())
    }

    fn resolve_trait_declaration(
        &mut self,
        trait_: &mut crate::ast::traits::Trait,
    ) -> anyhow::Result<()> {
        self.templ_scope.push_scope(trait_.template.clone());
        for restriction in &mut trait_.template.restricted {
            for required_trait in &mut restriction.restrictions {
                for segment in &mut required_trait.v {
                    for argument in &mut segment.template_spec {
                        self.resolve_type_id(argument)?;
                    }
                }
            }
        }

        for function in trait_.functions.values_mut() {
            self.templ_scope.push_scope(function.template.clone());
            for (_, ty) in &mut function.parameters {
                self.resolve_type_id(ty)?;
            }
            if let Some(return_ty) = &mut function.return_ty {
                self.resolve_type_id(return_ty)?;
            }
            self.templ_scope.pop_scope();
        }

        for associated in trait_.associated_types.values_mut() {
            if let Some(default) = &mut associated.default {
                self.resolve_type_id(default)?;
            }
        }
        self.templ_scope.pop_scope();
        return Ok(());
    }

    fn resolve_imported_name(path: &QualifiedName, module: &Module) -> QualifiedName {
        // yo what was I cookin here
        if path.len() != 1 {
            return path.clone();
        }

        module
            .imports
            .iter()
            .find(|import| {
                !import.c_import
                    && import.path.last().map(|part| &part.ident)
                        == path.last().map(|part| &part.ident)
            })
            .map(|import| {
                let mut resolved = import.path.clone();
                if let (Some(source), Some(target)) = (path.last(), resolved.v.last_mut()) {
                    target.template_spec = source.template_spec.clone();
                }
                resolved
            })
            .unwrap_or_else(|| path.clone())
    }

    /*
     * register module definitions and expand path names
     */
    fn register_module_symbol_info(&mut self, module: &mut Module) -> anyhow::Result<()> {
        // TODO: resolve associated types and separate them from the QualifiedName
        for definition in &mut module.definitions {
            match &mut definition.kind {
                DefinitionKind::Module(child) => self.register_module_symbol_info(child)?,
                _ => self.register_global_definition(definition)?,
            }
        }

        // fuck you borrow checker
        let mut map = HashMap::new();
        for trait_ in &module.trait_impls {
            map.insert(
                trait_.trait_path.clone(),
                Self::resolve_imported_name(&trait_.trait_path, module),
            );
        }

        // register trait implementation
        // gotta also validate that the shape of the impl is the same as the trait def
        for trait_ in &mut module.trait_impls {
            trait_.trait_path = map[&trait_.trait_path].clone();
            if !self
                .ty_registry
                .traits
                .contains_key(&trait_declaration_name(&trait_.trait_path))
            {
                anyhow::bail!(
                    "implementation refers to unknown trait: {}",
                    trait_.trait_path
                );
            }

            self.templ_scope.push_scope(trait_.templates.clone());
            self.resolve_type_id(&mut trait_.target)?;
            self.self_ = Some(trait_.target.clone());
            for segment in &mut trait_.trait_path.v {
                for argument in &mut segment.template_spec {
                    self.resolve_type_id(argument)?;
                }
            }
            for definition in &mut trait_.definitions {
                self.process_definition(definition)?;
            }
            self.templ_scope.pop_scope();
            self.self_ = None;

            self.ty_registry.type_trait_impl(&trait_);
        }

        return Ok(());
    }

    fn process_module_implementations(&mut self, module: &mut Module) -> anyhow::Result<()> {
        for implementation in &mut module.impls {
            let mut target = TypeID::named(implementation.target.clone());
            self.resolve_type_id(&mut target)?;
            let target_name = if let TypeIDKind::Named(name) = &target.kind {
                implementation.target = name.clone();
                name.clone()
            } else {
                anyhow::bail!("inherent implementation target `{target}` is not a named type")
            };
            self.self_ = Some(target.clone());

            for definition in &mut implementation.definitions {
                self.process_definition(definition)?;

                if let DefinitionKind::FunctionDefinition(function) = &definition.kind {
                    let method_name = definition
                        .name
                        .last()
                        .ok_or_else(|| anyhow::anyhow!("method definition has no name"))?
                        .ident
                        .clone();
                    let TypeIDKind::Function(function_type) = function.decl.into_type().kind else {
                        unreachable!("function declaration did not produce a function type")
                    };

                    self.ty_registry
                        .types
                        .get_mut(&target)
                        .ok_or_else(|| anyhow::anyhow!("type `{target}` is not registered"))?
                        .methods
                        .insert(method_name.clone(), function_type);

                    let symbol_name = target_name.joined(method_name);
                    self.scope.register_function(&symbol_name, &function.decl);
                }
            }

            self.self_ = None;
        }

        for definition in &mut module.definitions {
            if let DefinitionKind::Module(child) = &mut definition.kind {
                let previous_namespace =
                    std::mem::replace(&mut self.current_namespace, definition.name.clone());
                self.process_module_implementations(child)?;
                self.current_namespace = previous_namespace;
            }
        }

        Ok(())
    }

    /*
     * register module definitions and expand path names
     */
    fn register_module_type_info(&mut self, module: &mut Module) -> anyhow::Result<()> {
        for definition in &mut module.definitions {
            match &mut definition.kind {
                DefinitionKind::Module(child) => self.register_module_type_info(child)?,
                DefinitionKind::Trait(trait_) => {
                    self.resolve_trait_declaration(trait_)?;
                    self.ty_registry
                        .traits
                        .insert(definition.name.clone(), trait_.clone());
                }
                DefinitionKind::Type(type_shape) => {
                    self.ty_registry.types.insert(
                        TypeID::named(definition.name.clone()),
                        TypeData::new(type_shape.clone()),
                    );
                }
                _ => {}
            }
        }

        Ok(())
    }

    pub fn new() -> Validator {
        let mut v = Validator::default();
        // register the primitive types
        // int register
        for bit_size in &[8, 16, 32, 64] {
            v.ty_registry
                .types
                .insert(TypeID::int_p(*bit_size), TypeData::generate_int(*bit_size));
            v.ty_registry.types.insert(
                TypeID::uint_p(*bit_size),
                TypeData::generate_uint(*bit_size),
            );
        }
        // float register
        for bit_size in &[32, 64] {
            v.ty_registry.types.insert(
                TypeID::float_p(*bit_size),
                TypeData::generate_float(*bit_size),
            );
        }
        // void register
        v.ty_registry
            .types
            .insert(TypeID::void(), TypeData::new(TypeShape::void()));

        // bool register
        v.ty_registry
            .register_type(TypeID::bool(), TypeShape::bool());

        return v;
    }

    fn process_expression_value(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        if exp.val_kind.is_some() {
            return Ok(());
        }
        use crate::ast::expressions::ExpressionKind as EK;
        exp.val_kind = Some(match &mut *exp.kind {
            EK::MemberAccess(_) => ValueKind::Place,
            EK::Identifier(_) => ValueKind::Place,

            EK::Literal(_) => ValueKind::Value,
            EK::StructInit(_) => ValueKind::Value,
            EK::Call(_) => ValueKind::Value,
            EK::Associated(_, _) => ValueKind::Value,
            EK::Reference(_) => ValueKind::Place,
            EK::Block(_) => ValueKind::Value,
            EK::If(_) => ValueKind::Value,
            EK::Loop(_) => ValueKind::Value,
            EK::While(_) => ValueKind::Value,
            EK::Assignment(_, _) => ValueKind::Value,
            EK::Casting(_, _) => ValueKind::Value,
            EK::TraitCall(_) => ValueKind::Value,
            EK::Intrinsic(_) => ValueKind::Value,

            td => todo!("{td:?}"),
        });

        return Ok(());
    }

    fn process_expression(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        self.process_expression_ty(exp)?;
        self.process_expression_value(exp)?;

        return Ok(());
    }

    fn process_definition(&mut self, def: &mut Definition) -> anyhow::Result<()> {
        use crate::ast::DefinitionKind as DK;
        let definition_name = def.name.clone();
        match &mut def.kind {
            DK::FunctionDefinition(func) => {
                self.templ_scope.push_scope(func.decl.template.clone());
                for (_, ty) in &mut func.decl.parameters {
                    self.resolve_type_id(ty)?;
                }
                if let Some(return_ty) = &mut func.decl.return_ty {
                    self.resolve_type_id(return_ty)?;
                }

                self.scope.register_function(&definition_name, &func.decl);

                self.scope.push_scope();
                for (name, ty) in &func.decl.parameters {
                    self.scope.register_local(&name.into(), ty.clone());
                }

                use crate::ast::statements::StatementKind as ST;
                for stmt in &mut func.body.statements {
                    match &mut stmt.kind {
                        ST::Return(Some(exp)) => self.process_expression(exp)?,
                        ST::Return(None) => {}
                        ST::Definition(def) => self.process_definition(def)?,
                        ST::Expression(exp) => self.process_expression(exp)?,
                        _ => todo!(),
                    }
                }
                self.scope.pop_scope();
                self.templ_scope.pop_scope();
            }
            DK::Variable(var) => {
                if let Some(ty) = &mut var.ty {
                    self.resolve_type_id(ty)?;
                }
                self.process_expression(&mut var.value)?;
                if var.ty.is_none() {
                    var.ty = Some(var.value.ret_ty.clone().unwrap());
                }
                self.scope
                    .register_local(&def.name, var.ty.clone().unwrap());
            }
            // do nothing on types, they are handled by the registry
            DK::Type(_) => {}
            DK::Trait(_) => {}
            DK::Module(module) => {
                let previous_namespace =
                    std::mem::replace(&mut self.current_namespace, definition_name);
                let previous_imports = std::mem::replace(
                    &mut self.current_imports,
                    module
                        .imports
                        .iter()
                        .filter(|import| !import.c_import)
                        .map(|import| import.path.clone())
                        .collect(),
                );
                for definition in &mut module.definitions {
                    self.process_definition(definition)?;
                }
                self.current_namespace = previous_namespace;
                self.current_imports = previous_imports;
            }
            td => {
                todo!("{td:?}")
            }
        };
        return Ok(());
    }

    pub fn register_global_definition(&mut self, def: &Definition) -> anyhow::Result<()> {
        use crate::ast::DefinitionKind as DK;
        let name = def.name.clone();
        match &def.kind {
            DK::FunctionDefinition(func) => {
                self.scope.register_function(&name, &func.decl);
            }
            DK::FunctionC(func) => {
                self.scope.register_c_function(&name, &func);
            }
            // do nothing they are registered in a previous pass
            DK::Trait(_) | DK::Module(_) | DK::Type(_) => {}
            td => todo!("{td:?}"),
        }
        return Ok(());
    }

    pub fn process_project<'a>(
        mut self,
        mut project: Project,
        ccache: &mut CCache<'a>,
    ) -> anyhow::Result<CompileUnit> {
        for dependency in project.external_projects.values_mut() {
            self.register_module_type_info(&mut dependency.root_module)?;
        }
        self.register_module_type_info(&mut project.root_module)?;

        for dependency in project.external_projects.values_mut() {
            self.register_module_symbol_info(&mut dependency.root_module)?;
        }
        self.register_module_symbol_info(&mut project.root_module)?;

        self.current_namespace = QualifiedName::from(project.name.clone());
        self.current_imports = project
            .root_module
            .imports
            .iter()
            .filter(|import| !import.c_import)
            .map(|import| import.path.clone())
            .collect();

        for import in &project.root_module.imports {
            if import.c_import {
                let header = import.path.v[0].ident.clone();
                ccache.resolve_c_definitions(header)?;
                let def = ccache.get_definition(&import.path)?;
                self.register_global_definition(def)?;
            }
        }

        for (_, project) in &mut project.external_projects {
            for def in &mut project.root_module.definitions {
                self.process_definition(def)?;
            }
        }
        self.process_module_implementations(&mut project.root_module)?;
        for def in &mut project.root_module.definitions {
            self.process_definition(def)?;
        }

        return Ok(CompileUnit::new(self.ty_registry, self.scope, project));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ast::{
            Visibility,
            function::FunctionDeclaration,
            traits::{AssociatedTypeDeclaration, Trait},
        },
        general::types::templates::Restriction,
    };

    #[test]
    fn resolves_named_types_from_the_active_template_scope() -> anyhow::Result<()> {
        let mut validator = Validator::new();
        validator.templ_scope.push_scope(TemplateRes {
            restricted: vec![Restriction {
                name: "T".into(),
                restrictions: vec![],
            }],
        });
        let mut ty = TypeID::pointer(TypeID::named(QualifiedName::from("T")));

        validator.resolve_type_id(&mut ty)?;

        assert_eq!(ty, TypeID::pointer(TypeID::template("T".into())));
        Ok(())
    }

    #[test]
    fn resolves_template_parameters_nested_in_named_types() -> anyhow::Result<()> {
        let mut validator = Validator::new();
        validator.templ_scope.push_scope(TemplateRes {
            restricted: vec![Restriction {
                name: "T".into(),
                restrictions: vec![],
            }],
        });
        let mut container = QualifiedName::from("Container");
        container.v[0]
            .template_spec
            .push(TypeID::named(QualifiedName::from("T")));
        validator.ty_registry.register_type(
            TypeID::named(QualifiedName::from("Container")),
            TypeShape::template(Vec::new()),
        );
        let mut ty = TypeID::named(container);

        validator.resolve_type_id(&mut ty)?;

        let TypeIDKind::Named(resolved) = ty.kind else {
            unreachable!()
        };
        assert_eq!(
            resolved.last().unwrap().template_spec,
            vec![TypeID::template("T".into())]
        );
        Ok(())
    }

    #[test]
    fn resolves_self_to_the_current_method_type() -> anyhow::Result<()> {
        let mut validator = Validator::new();
        let current_type = TypeID::named(QualifiedName::from("test_project::Data"));
        validator.self_ = Some(current_type.clone());

        let mut ty = TypeID::mutable_pointer(TypeID::self_());
        validator.resolve_type_id(&mut ty)?;

        assert_eq!(ty, TypeID::mutable_pointer(current_type));
        Ok(())
    }

    #[test]
    fn register_module_resolves_trait_template_types_before_registration() -> anyhow::Result<()> {
        let template = TemplateRes {
            restricted: vec![Restriction {
                name: "T".into(),
                restrictions: vec![],
            }],
        };
        let named_t = TypeID::named(QualifiedName::from("T"));
        let trait_definition = Trait {
            functions: HashMap::from([(
                "convert".into(),
                FunctionDeclaration {
                    attributes: vec![],
                    constant: false,
                    varidic: false,
                    return_ty: Some(named_t.clone()),
                    parameters: vec![("value".into(), named_t.clone())],
                    template: TemplateRes::default(),
                },
            )]),
            associated_types: HashMap::from([(
                "Output".into(),
                AssociatedTypeDeclaration {
                    default: Some(named_t),
                },
            )]),
            template,
        };
        let mut module = Module::new();
        module.definitions.push(Definition {
            kind: DefinitionKind::Trait(trait_definition),
            visibility: Visibility::Public,
            name: QualifiedName::from("Convert"),
            source: Default::default(),
        });
        let mut validator = Validator::new();

        validator.register_module_type_info(&mut module)?;

        let registered = &validator.ty_registry.traits[&QualifiedName::from("Convert")];
        assert_eq!(
            registered.functions["convert"].parameters[0].1,
            TypeID::template("T".into())
        );
        assert_eq!(
            registered.functions["convert"].return_ty,
            Some(TypeID::template("T".into()))
        );
        assert_eq!(
            registered.associated_types["Output"].default,
            Some(TypeID::template("T".into()))
        );
        Ok(())
    }

    #[test]
    fn resolving_an_imported_trait_preserves_its_type_arguments() {
        let mut module = Module::new();
        module.add_import(QualifiedName::from("core::traits::Add"));

        let mut add = QualifiedName::from("Add");
        add.v[0].template_spec.push(TypeID::int_p(32));

        let resolved = Validator::resolve_imported_name(&add, &module);

        assert_eq!(resolved.v.len(), 3);
        assert_eq!(resolved.last().unwrap().ident, "Add");
        assert_eq!(
            resolved.last().unwrap().template_spec,
            vec![TypeID::int_p(32)]
        );
        assert_eq!(
            trait_declaration_name(&resolved),
            QualifiedName::from("core::traits::Add")
        );
    }
}
