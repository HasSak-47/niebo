use std::collections::HashMap;

use crate::{
    ast::{
        Definition, DefinitionKind, Implementation, TraitImplementation,
        expressions::{Expression, ExpressionKind, TraitCall},
        function::{FunctionDeclaration, FunctionDefinition},
        module::Module,
        project::Project,
        statements::{Statement, StatementKind},
    },
    general::{naming::QualifiedName, types::typeid::TypeID},
    ir::generator::IRGenerator,
    validation::{Scope, ty_registry::TypeRegistry},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DefinitionId(usize);

#[derive(Clone, Debug)]
enum DefinitionLocation {
    Module {
        project_path: Vec<String>,
        module_path: Vec<usize>,
        definition: usize,
    },
    Implementation {
        project_path: Vec<String>,
        module_path: Vec<usize>,
        implementation: usize,
        definition: usize,
    },
    TraitImplementation {
        project_path: Vec<String>,
        module_path: Vec<usize>,
        implementation: usize,
        definition: usize,
    },
}

#[derive(Clone, Debug)]
struct ImplementationLocation {
    project_path: Vec<String>,
    module_path: Vec<usize>,
    implementation: usize,
}

pub struct CompileUnit {
    pub project: Project,
    scope: Scope,
    ty_registry: TypeRegistry,

    locations: Vec<DefinitionLocation>,
    definitions: HashMap<QualifiedName, DefinitionId>,
    functions: HashMap<QualifiedName, DefinitionId>,
    traits: HashMap<QualifiedName, DefinitionId>,
    implementations: HashMap<QualifiedName, Vec<ImplementationLocation>>,
    trait_implementations: HashMap<QualifiedName, Vec<ImplementationLocation>>,
    trait_methods: HashMap<QualifiedName, Vec<(TypeID, DefinitionId)>>,
}

impl CompileUnit {
    pub fn new(ty_registry: TypeRegistry, scope: Scope, project: Project) -> CompileUnit {
        let mut unit = CompileUnit {
            project,
            scope,
            ty_registry,
            locations: Vec::new(),
            definitions: HashMap::new(),
            functions: HashMap::new(),
            traits: HashMap::new(),
            implementations: HashMap::new(),
            trait_implementations: HashMap::new(),
            trait_methods: HashMap::new(),
        };
        unit.index_project(&[]);
        unit
    }

    pub fn definition_id(&self, name: &QualifiedName) -> Option<DefinitionId> {
        self.definitions.get(name).copied()
    }

    pub fn find_definition(&self, name: &QualifiedName) -> Option<&Definition> {
        self.definition_id(name).map(|id| self.definition(id))
    }

    pub fn find_function(&self, name: &QualifiedName) -> Option<&Definition> {
        self.functions
            .get(name)
            .copied()
            .map(|id| self.definition(id))
    }

    pub fn find_function_declaration(&self, name: &QualifiedName) -> Option<&FunctionDeclaration> {
        match &self.find_function(name)?.kind {
            DefinitionKind::FunctionDeclaration(function) => Some(function),
            DefinitionKind::FunctionDefinition(function) => Some(&function.decl),
            _ => None,
        }
    }

    pub fn find_function_definition(&self, name: &QualifiedName) -> Option<&FunctionDefinition> {
        match &self.find_function(name)?.kind {
            DefinitionKind::FunctionDefinition(function) => Some(function),
            _ => None,
        }
    }

    pub fn find_trait_definition(&self, name: &QualifiedName) -> Option<&Definition> {
        self.traits.get(name).copied().map(|id| self.definition(id))
    }

    pub fn find_implementations(&self, target: &QualifiedName) -> Vec<&Implementation> {
        self.implementations
            .get(target)
            .into_iter()
            .flatten()
            .map(|location| self.implementation_at(location))
            .collect()
    }

    pub fn find_trait_implementation(
        &self,
        trait_name: &QualifiedName,
        target: &TypeID,
    ) -> Option<&TraitImplementation> {
        let name = crate::validation::ty_registry::trait_declaration_name(trait_name);
        self.trait_implementations
            .get(&name)
            .into_iter()
            .flatten()
            .find_map(|location| {
                let implementation = self.trait_implementation_at(location);
                let mut substitutions = HashMap::new();
                TypeID::match_type_pattern(&implementation.target, target, &mut substitutions)
                    .then_some(implementation)
            })
    }

    /// Resolve the single method selected by a trait call.
    pub fn find_trait_method(&self, call: &TraitCall) -> Option<Definition> {
        let trait_name = crate::validation::ty_registry::trait_declaration_name(&call.trait_name);
        let trait_method = trait_name.joined(call.method.clone());
        self.trait_methods
            .get(&trait_method)
            .into_iter()
            .flatten()
            .find_map(|(pattern, id)| {
                let mut substitutions = HashMap::new();
                if !TypeID::match_type_pattern(pattern, &call.self_, &mut substitutions) {
                    return None;
                }
                Some(specialize_definition(
                    self.definition(*id).clone(),
                    &substitutions,
                ))
            })
    }

    fn ex_pass(&mut self, ex: &mut Expression) -> anyhow::Result<()> {
        match ex.kind.as_mut() {
            ExpressionKind::TraitCall(t) => {
                let call = t.clone();
                let Some(definition) = self.find_trait_method(&call) else {
                    anyhow::bail!("failed to resolve trait call `{}`", call);
                };
                let DefinitionKind::FunctionDefinition(func) = definition.kind else {
                    anyhow::bail!(
                        "trait method `{}` is not a function definition",
                        call.method
                    );
                };

                if func
                    .decl
                    .attributes
                    .iter()
                    .any(|attr| attr.name == QualifiedName::from("noop"))
                {
                    assert_eq!(call.params.len(), 1);
                    *ex = call.params[0].clone();
                    return self.ex_pass(ex);
                }

                if func
                    .decl
                    .attributes
                    .iter()
                    .any(|attr| attr.name == QualifiedName::from("inline"))
                    && func.body.statements.len() == 1
                    && let StatementKind::Return(Some(ret)) = &func.body.statements[0].kind
                {
                    assert_eq!(func.decl.parameters.len(), call.params.len());
                    let bindings = func
                        .decl
                        .parameters
                        .iter()
                        .map(|(name, _)| name.clone())
                        .zip(call.params.iter().cloned())
                        .collect::<HashMap<_, _>>();
                    let mut inlined = ret.clone();
                    substitute_call_arguments(&mut inlined, &bindings);
                    *ex = inlined;
                    return self.ex_pass(ex);
                }

                for parameter in &mut t.params {
                    self.ex_pass(parameter)?;
                }
            }
            ExpressionKind::MethodCall(call) => {
                self.ex_pass(&mut call.object)?;
                for parameter in &mut call.params {
                    self.ex_pass(parameter)?;
                }
            }
            ExpressionKind::StructInit(init) => {
                for (_, value) in &mut init.params {
                    self.ex_pass(value)?;
                }
            }
            ExpressionKind::Intrinsic(intrinsic) => {
                for param in &mut intrinsic.parameters {
                    self.ex_pass(param)?;
                }
            }
            ExpressionKind::Loop(loop_) => {
                self.ex_pass(&mut loop_.body)?;
            }
            ExpressionKind::Block(block) => {
                for stmt in &mut block.statements {
                    self.stmt_pass(stmt)?;
                }
            }
            ExpressionKind::If(cond) => {
                self.ex_pass(&mut cond.condition)?;
                self.ex_pass(&mut cond.then)?;
                if let Some(s) = &mut cond.else_ {
                    self.ex_pass(s)?;
                }
            }
            ExpressionKind::Assignment(a, b) => {
                self.ex_pass(a)?;
                self.ex_pass(b)?;
            }
            ExpressionKind::MemberAccess(access) => {
                self.ex_pass(&mut access.object)?;
            }
            ExpressionKind::Reference(reference) => {
                self.ex_pass(&mut reference.operand)?;
            }
            ExpressionKind::UnaryOperation(operation) => {
                self.ex_pass(&mut operation.operand)?;
            }
            ExpressionKind::BinaryOperation(operation) => {
                for operand in &mut operation.operands {
                    self.ex_pass(operand)?;
                }
            }
            ExpressionKind::Call(call) => {
                self.ex_pass(&mut call.called)?;
                for parameter in &mut call.parameters {
                    self.ex_pass(parameter)?;
                }
            }
            ExpressionKind::Casting(value, _) => {
                self.ex_pass(value)?;
            }
            ExpressionKind::While(_)
            | ExpressionKind::Identifier(_)
            | ExpressionKind::Literal(_)
            | ExpressionKind::Associated(_, _) => {}
        }

        return Ok(());
    }
    fn stmt_pass(&mut self, stmt: &mut Statement) -> anyhow::Result<()> {
        match &mut stmt.kind {
            StatementKind::Expression(exp) => {
                self.ex_pass(exp)?;
            }
            StatementKind::Definition(definition) => self.def_pass(definition)?,
            StatementKind::Return(Some(exp)) | StatementKind::Value(Some(exp)) => {
                self.ex_pass(exp)?;
            }
            _ => {}
        }

        return Ok(());
    }
    fn def_pass(&mut self, def: &mut Definition) -> anyhow::Result<()> {
        match &mut def.kind {
            DefinitionKind::Module(md) => {
                for def in &mut md.definitions {
                    self.def_pass(def)?;
                }
            }

            DefinitionKind::FunctionDefinition(func) => {
                for stmt in &mut func.body.statements {
                    self.stmt_pass(stmt)?;
                }
            }
            DefinitionKind::Variable(variable) | DefinitionKind::VarC(variable) => {
                self.ex_pass(&mut variable.value)?;
            }
            DefinitionKind::Implementation(implementation) => {
                for definition in &mut implementation.definitions {
                    self.def_pass(definition)?;
                }
            }
            DefinitionKind::TraitImplementation(implementation) => {
                for definition in &mut implementation.definitions {
                    self.def_pass(definition)?;
                }
            }
            _ => {}
        }

        return Ok(());
    }

    pub fn module_pass(&mut self, md: &mut Module) -> anyhow::Result<()> {
        for def in &mut md.definitions {
            self.def_pass(def)?;
        }

        for i in &mut md.impls {
            for def in &mut i.definitions {
                self.def_pass(def)?;
            }
        }

        return Ok(());
    }

    pub fn compiler_pass(mut self) -> anyhow::Result<IRGenerator> {
        let mut p = self.project.clone();
        self.module_pass(&mut p.root_module)?;
        self.project = p;
        return Ok(IRGenerator {
            ty_registry: self.ty_registry,
            scope: self.scope,
            project: self.project,
        });
    }

    fn index_project(&mut self, project_path: &[String]) {
        let (module, dependencies) = {
            let project = project_at(&self.project, project_path);
            (
                project.root_module.clone(),
                project
                    .external_projects
                    .keys()
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        };
        self.index_module(project_path, &module, &[]);

        for dependency in dependencies {
            let mut path = project_path.to_vec();
            path.push(dependency);
            self.index_project(&path);
        }
    }

    fn index_module(&mut self, project_path: &[String], module: &Module, module_path: &[usize]) {
        for (index, definition) in module.definitions.iter().enumerate() {
            let id = self.add_location(DefinitionLocation::Module {
                project_path: project_path.to_vec(),
                module_path: module_path.to_vec(),
                definition: index,
            });
            self.definitions
                .entry(definition.name.clone())
                .or_insert(id);

            match &definition.kind {
                DefinitionKind::FunctionDeclaration(_) | DefinitionKind::FunctionDefinition(_) => {
                    self.functions.entry(definition.name.clone()).or_insert(id);
                }
                DefinitionKind::Trait(_) => {
                    self.traits.entry(definition.name.clone()).or_insert(id);
                }
                DefinitionKind::Module(child) => {
                    let mut child_path = module_path.to_vec();
                    child_path.push(index);
                    self.index_module(project_path, child, &child_path);
                }
                _ => {}
            }
        }

        for (index, implementation) in module.impls.iter().enumerate() {
            self.implementations
                .entry(implementation.target.clone())
                .or_default()
                .push(ImplementationLocation {
                    project_path: project_path.to_vec(),
                    module_path: module_path.to_vec(),
                    implementation: index,
                });
            self.index_impl_methods(
                project_path,
                module_path,
                index,
                implementation.definitions.as_slice(),
                false,
            );
        }

        for (index, implementation) in module.trait_impls.iter().enumerate() {
            let trait_name =
                crate::validation::ty_registry::trait_declaration_name(&implementation.trait_path);
            self.trait_implementations
                .entry(trait_name.clone())
                .or_default()
                .push(ImplementationLocation {
                    project_path: project_path.to_vec(),
                    module_path: module_path.to_vec(),
                    implementation: index,
                });
            self.index_impl_methods(
                project_path,
                module_path,
                index,
                implementation.definitions.as_slice(),
                true,
            );
        }
    }

    fn index_impl_methods(
        &mut self,
        project_path: &[String],
        module_path: &[usize],
        implementation: usize,
        definitions: &[Definition],
        trait_impl: bool,
    ) {
        for (definition_index, definition) in definitions.iter().enumerate() {
            let is_function = matches!(
                definition.kind,
                DefinitionKind::FunctionDeclaration(_) | DefinitionKind::FunctionDefinition(_)
            );
            if !is_function {
                continue;
            }

            let location = if trait_impl {
                DefinitionLocation::TraitImplementation {
                    project_path: project_path.to_vec(),
                    module_path: module_path.to_vec(),
                    implementation,
                    definition: definition_index,
                }
            } else {
                DefinitionLocation::Implementation {
                    project_path: project_path.to_vec(),
                    module_path: module_path.to_vec(),
                    implementation,
                    definition: definition_index,
                }
            };
            let id = self.add_location(location);
            let method = definition.name.last().expect("implementation method name");
            self.functions.entry(definition.name.clone()).or_insert(id);

            if trait_impl {
                let trait_implementation =
                    &self.module_at(project_path, module_path).trait_impls[implementation];
                let trait_name = crate::validation::ty_registry::trait_declaration_name(
                    &trait_implementation.trait_path,
                );
                let target = trait_implementation.target.clone();
                self.trait_methods
                    .entry(trait_name.joined(method.ident.clone()))
                    .or_default()
                    .push((target, id));
            } else {
                let implementation =
                    &self.module_at(project_path, module_path).impls[implementation];
                self.functions
                    .entry(implementation.target.joined(method.ident.clone()))
                    .or_insert(id);
            }
        }
    }

    fn add_location(&mut self, location: DefinitionLocation) -> DefinitionId {
        let id = DefinitionId(self.locations.len());
        self.locations.push(location);
        id
    }

    fn definition(&self, id: DefinitionId) -> &Definition {
        match &self.locations[id.0] {
            DefinitionLocation::Module {
                project_path,
                module_path,
                definition,
            } => &self.module_at(project_path, module_path).definitions[*definition],
            DefinitionLocation::Implementation {
                project_path,
                module_path,
                implementation,
                definition,
            } => {
                &self.module_at(project_path, module_path).impls[*implementation].definitions
                    [*definition]
            }
            DefinitionLocation::TraitImplementation {
                project_path,
                module_path,
                implementation,
                definition,
            } => {
                &self.module_at(project_path, module_path).trait_impls[*implementation].definitions
                    [*definition]
            }
        }
    }

    fn implementation_at(&self, location: &ImplementationLocation) -> &Implementation {
        &self
            .module_at(&location.project_path, &location.module_path)
            .impls[location.implementation]
    }

    fn trait_implementation_at(&self, location: &ImplementationLocation) -> &TraitImplementation {
        &self
            .module_at(&location.project_path, &location.module_path)
            .trait_impls[location.implementation]
    }

    fn module_at(&self, project_path: &[String], module_path: &[usize]) -> &Module {
        let project = project_at(&self.project, project_path);
        let mut module = &project.root_module;
        for index in module_path {
            let DefinitionKind::Module(child) = &module.definitions[*index].kind else {
                unreachable!("indexed module path must point to a module")
            };
            module = child;
        }
        module
    }
}

fn project_at<'a>(root: &'a Project, path: &[String]) -> &'a Project {
    let mut project = root;
    for component in path {
        project = project
            .external_projects
            .get(component)
            .expect("indexed dependency must exist");
    }
    project
}

fn specialize_definition(
    mut definition: Definition,
    substitutions: &HashMap<String, TypeID>,
) -> Definition {
    definition.name = substitute_name(&definition.name, substitutions);
    match &mut definition.kind {
        DefinitionKind::FunctionDeclaration(function) => {
            specialize_declaration(function, substitutions);
        }
        DefinitionKind::FunctionDefinition(function) => {
            specialize_declaration(&mut function.decl, substitutions);
            for ty in &mut function.specialization.initialized {
                *ty = ty.substitute_templates(substitutions);
            }
            specialize_block(&mut function.body, substitutions);
        }
        _ => {}
    }
    definition
}

fn specialize_declaration(
    declaration: &mut FunctionDeclaration,
    substitutions: &HashMap<String, TypeID>,
) {
    for (_, ty) in &mut declaration.parameters {
        *ty = ty.substitute_templates(substitutions);
    }
    if let Some(ty) = &mut declaration.return_ty {
        *ty = ty.substitute_templates(substitutions);
    }
}

fn specialize_block(
    block: &mut crate::ast::expressions::block::Block,
    substitutions: &HashMap<String, TypeID>,
) {
    for statement in &mut block.statements {
        match &mut statement.kind {
            StatementKind::Definition(definition) => {
                let specialized = specialize_definition(definition.clone(), substitutions);
                *definition = specialized;
            }
            StatementKind::Expression(expression)
            | StatementKind::Return(Some(expression))
            | StatementKind::Value(Some(expression)) => {
                specialize_expression(expression, substitutions);
            }
            _ => {}
        }
    }
}

fn specialize_expression(expression: &mut Expression, substitutions: &HashMap<String, TypeID>) {
    if let Some(ty) = &mut expression.ret_ty {
        *ty = ty.substitute_templates(substitutions);
    }

    match expression.kind.as_mut() {
        ExpressionKind::MethodCall(call) => {
            specialize_expression(&mut call.object, substitutions);
            call.method = substitute_segment(&call.method, substitutions);
            for parameter in &mut call.params {
                specialize_expression(parameter, substitutions);
            }
        }
        ExpressionKind::MemberAccess(access) => {
            specialize_expression(&mut access.object, substitutions);
            access.member = substitute_segment(&access.member, substitutions);
        }
        ExpressionKind::StructInit(init) => {
            init.id = init.id.substitute_templates(substitutions);
            for (_, value) in &mut init.params {
                specialize_expression(value, substitutions);
            }
        }
        ExpressionKind::Block(block) => specialize_block(block, substitutions),
        ExpressionKind::If(conditional) => {
            specialize_expression(&mut conditional.condition, substitutions);
            specialize_expression(&mut conditional.then, substitutions);
            if let Some(else_) = &mut conditional.else_ {
                specialize_expression(else_, substitutions);
            }
        }
        ExpressionKind::Loop(loop_) => specialize_expression(&mut loop_.body, substitutions),
        ExpressionKind::While(while_) => {
            specialize_expression(&mut while_.condition, substitutions);
            specialize_expression(&mut while_.then, substitutions);
        }
        ExpressionKind::Intrinsic(intrinsic) => {
            match &mut intrinsic.kind {
                crate::ast::expressions::intrinsic::IntrinsicKind::PrimitiveCoersion(ty)
                | crate::ast::expressions::intrinsic::IntrinsicKind::PtrCastring(ty) => {
                    *ty = ty.substitute_templates(substitutions);
                }
                _ => {}
            }
            for parameter in &mut intrinsic.parameters {
                specialize_expression(parameter, substitutions);
            }
        }
        ExpressionKind::BinaryOperation(operation) => {
            for operand in &mut operation.operands {
                specialize_expression(operand, substitutions);
            }
        }
        ExpressionKind::UnaryOperation(operation) => {
            specialize_expression(&mut operation.operand, substitutions);
        }
        ExpressionKind::Reference(reference) => {
            specialize_expression(&mut reference.operand, substitutions);
        }
        ExpressionKind::Call(call) => {
            specialize_expression(&mut call.called, substitutions);
            for parameter in &mut call.parameters {
                specialize_expression(parameter, substitutions);
            }
        }
        ExpressionKind::Assignment(left, right) => {
            specialize_expression(left, substitutions);
            specialize_expression(right, substitutions);
        }
        ExpressionKind::Casting(value, ty) => {
            specialize_expression(value, substitutions);
            *ty = ty.substitute_templates(substitutions);
        }
        ExpressionKind::Associated(owner, name) => {
            *owner = owner.substitute_templates(substitutions);
            *name = substitute_name(name, substitutions);
        }
        ExpressionKind::TraitCall(call) => {
            call.self_ = call.self_.substitute_templates(substitutions);
            call.trait_name = substitute_name(&call.trait_name, substitutions);
            for parameter in &mut call.params {
                specialize_expression(parameter, substitutions);
            }
        }
        ExpressionKind::Identifier(name) => {
            *name = substitute_name(name, substitutions);
        }
        ExpressionKind::Literal(_) => {}
    }
}

fn substitute_call_arguments(expression: &mut Expression, bindings: &HashMap<String, Expression>) {
    if let ExpressionKind::Identifier(name) = &*expression.kind {
        if let Some(argument) = name.last().and_then(|segment| bindings.get(&segment.ident)) {
            *expression = argument.clone();
            return;
        }
    }

    match expression.kind.as_mut() {
        ExpressionKind::MethodCall(call) => {
            substitute_call_arguments(&mut call.object, bindings);
            for parameter in &mut call.params {
                substitute_call_arguments(parameter, bindings);
            }
        }
        ExpressionKind::MemberAccess(access) => {
            substitute_call_arguments(&mut access.object, bindings);
        }
        ExpressionKind::StructInit(init) => {
            for (_, value) in &mut init.params {
                substitute_call_arguments(value, bindings);
            }
        }
        ExpressionKind::Block(block) => {
            for statement in &mut block.statements {
                match &mut statement.kind {
                    StatementKind::Definition(definition) => {
                        if let DefinitionKind::Variable(variable) = &mut definition.kind {
                            substitute_call_arguments(&mut variable.value, bindings);
                        }
                    }
                    StatementKind::Expression(expression)
                    | StatementKind::Return(Some(expression))
                    | StatementKind::Value(Some(expression)) => {
                        substitute_call_arguments(expression, bindings);
                    }
                    _ => {}
                }
            }
        }
        ExpressionKind::If(conditional) => {
            substitute_call_arguments(&mut conditional.condition, bindings);
            substitute_call_arguments(&mut conditional.then, bindings);
            if let Some(else_) = &mut conditional.else_ {
                substitute_call_arguments(else_, bindings);
            }
        }
        ExpressionKind::Loop(loop_) => substitute_call_arguments(&mut loop_.body, bindings),
        ExpressionKind::While(while_) => {
            substitute_call_arguments(&mut while_.condition, bindings);
            substitute_call_arguments(&mut while_.then, bindings);
        }
        ExpressionKind::Intrinsic(intrinsic) => {
            for parameter in &mut intrinsic.parameters {
                substitute_call_arguments(parameter, bindings);
            }
        }
        ExpressionKind::BinaryOperation(operation) => {
            for operand in &mut operation.operands {
                substitute_call_arguments(operand, bindings);
            }
        }
        ExpressionKind::UnaryOperation(operation) => {
            substitute_call_arguments(&mut operation.operand, bindings);
        }
        ExpressionKind::Reference(reference) => {
            substitute_call_arguments(&mut reference.operand, bindings);
        }
        ExpressionKind::Call(call) => {
            substitute_call_arguments(&mut call.called, bindings);
            for parameter in &mut call.parameters {
                substitute_call_arguments(parameter, bindings);
            }
        }
        ExpressionKind::Assignment(left, right) => {
            substitute_call_arguments(left, bindings);
            substitute_call_arguments(right, bindings);
        }
        ExpressionKind::Casting(value, _) => substitute_call_arguments(value, bindings),
        ExpressionKind::TraitCall(call) => {
            for parameter in &mut call.params {
                substitute_call_arguments(parameter, bindings);
            }
        }
        ExpressionKind::Identifier(_)
        | ExpressionKind::Associated(_, _)
        | ExpressionKind::Literal(_) => {}
    }
}

fn substitute_name(
    name: &crate::general::naming::QualifiedName,
    substitutions: &HashMap<String, TypeID>,
) -> crate::general::naming::QualifiedName {
    crate::general::naming::QualifiedName {
        v: name
            .v
            .iter()
            .map(|segment| substitute_segment(segment, substitutions))
            .collect(),
    }
}

fn substitute_segment(
    segment: &crate::general::naming::QualifiedNameSegment,
    substitutions: &HashMap<String, TypeID>,
) -> crate::general::naming::QualifiedNameSegment {
    crate::general::naming::QualifiedNameSegment {
        ident: segment.ident.clone(),
        template_spec: segment
            .template_spec
            .iter()
            .map(|ty| ty.substitute_templates(substitutions))
            .collect(),
    }
}
