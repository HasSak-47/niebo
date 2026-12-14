use std::collections::HashMap;

use anyhow::{Context, Result, bail};

use crate::{
    ast::{
        Definition, DefinitionKind,
        expressions::{Expression, ExpressionKind, intrinsic::IntrinsicKind, literal::LiteralInfo},
        function::{FunctionC, FunctionDeclaration as AstDeclaration, FunctionDefinition},
        module::Module as AstModule,
        project::{Project, ProjectType},
        statements::{Statement, StatementKind},
    },
    general::{
        naming::QualifiedName,
        types::{
            typeid::{PrimitiveTypeID, TypeID, TypeIDKind},
            typeshape::TypeKind,
        },
    },
    ir::{self, *},
    validation::{
        Scope,
        ty_registry::{TypeRegistry, trait_declaration_name},
    },
};

pub struct IRGenerator {
    pub ty_registry: TypeRegistry,
    pub scope: Scope,
    pub project: Project,
}

impl IRGenerator {
    /// Consumes a validated project and returns its IR.
    pub fn generate(&self) -> Result<ir::Module> {
        let mut ir = ir::Module::default();
        // Header declarations are registered in `Scope` by the validator and
        // are not part of the source module's definitions.  Preserve them in
        // the IR so the LLVM lowerer can resolve direct calls such as
        // `printf` and `scanf` instead of treating them as unknown functions.
        for (name, function) in self.scope.c_functions() {
            ir.declarations.push(c_declaration(&name, &function));
        }
        collect_project_dependencies(&self.project, &self.ty_registry, &mut ir)?;
        collect(&self.project.root_module, &self.ty_registry, &mut ir, true)?;
        if matches!(self.project.ty, ProjectType::Executable) {
            let qualified = QualifiedName::from(format!("{}::main", self.project.name));
            let entry = QualifiedName::from("main");
            for declaration in &mut ir.declarations {
                if declaration.name == qualified {
                    declaration.name = entry.clone();
                }
            }
            for function in &mut ir.functions {
                if function.decl.name == qualified {
                    function.decl.name = entry.clone();
                }
            }
        }
        Ok(ir)
    }
}

fn collect_project_dependencies(
    project: &Project,
    registry: &TypeRegistry,
    output: &mut ir::Module,
) -> Result<()> {
    for dependency in project.external_projects.values() {
        collect_project_dependencies(dependency, registry, output)?;
        collect(&dependency.root_module, registry, output, true)?;
    }
    Ok(())
}

impl TryFrom<IRGenerator> for ir::Module {
    type Error = anyhow::Error;
    fn try_from(value: IRGenerator) -> Result<Self> {
        value.generate()
    }
}

fn collect(
    module: &AstModule,
    registry: &TypeRegistry,
    output: &mut ir::Module,
    bodies: bool,
) -> Result<()> {
    for def in &module.definitions {
        match &def.kind {
            DefinitionKind::FunctionDefinition(f) if bodies => {
                output
                    .functions
                    .push(FunctionLowerer::new(def, f, registry, &mut output.strings).lower()?);
            }
            DefinitionKind::FunctionDefinition(f) => {
                output.declarations.push(declaration(&def.name, &f.decl));
            }
            DefinitionKind::FunctionDeclaration(f) => {
                output.declarations.push(declaration(&def.name, f));
            }
            DefinitionKind::FunctionC(f) => output.declarations.push(c_declaration(&def.name, f)),
            DefinitionKind::Module(module) => collect(module, registry, output, bodies)?,
            _ => {}
        }
    }
    for implementation in &module.impls {
        for def in &implementation.definitions {
            collect_impl_definition(def, &implementation.target, registry, output, bodies)?;
        }
    }
    for implementation in &module.trait_impls {
        for def in &implementation.definitions {
            let declaration = trait_declaration_name(&implementation.trait_path);

            let mut specialized = false;
            for impl_registry in registry.generic_impl.values() {
                if let Some(entries) = impl_registry.traits.get(&declaration) {
                    for data in entries.values().filter(|data| !data.specialize.is_empty()) {
                        let target = implementation.target.substitute_templates(&data.specialize);
                        let path =
                            substitute_trait_path(&implementation.trait_path, &data.specialize);
                        collect_trait_impl_definition(
                            &path,
                            &target,
                            &data.specialize,
                            def,
                            registry,
                            output,
                            bodies,
                        )?;
                        specialized = true;
                    }
                }
            }

            if !specialized {
                collect_trait_impl_definition(
                    &implementation.trait_path,
                    &implementation.target,
                    &HashMap::new(),
                    def,
                    registry,
                    output,
                    bodies,
                )?;
            }
        }
    }
    Ok(())
}

fn collect_trait_impl_definition(
    trait_path: &QualifiedName,
    target: &TypeID,
    substitutions: &HashMap<String, TypeID>,
    def: &Definition,
    registry: &TypeRegistry,
    output: &mut ir::Module,
    bodies: bool,
) -> Result<()> {
    let Some(method) = def.name.last() else {
        return Ok(());
    };
    if contains_template(target) {
        return Ok(());
    }

    let name = mangle_trait_method(trait_path, &method.ident, Some(target));
    let mut named = def.clone();

    named.name = name.clone();
    if let DefinitionKind::FunctionDefinition(function) = &mut named.kind {
        for (_, ty) in &mut function.decl.parameters {
            *ty = ty.substitute_templates(substitutions);
        }
        if let Some(ty) = &mut function.decl.return_ty {
            *ty = ty.substitute_templates(substitutions);
        }
        specialize_block(&mut function.body, substitutions);
    }
    match &named.kind {
        DefinitionKind::FunctionDefinition(f) if bodies => output
            .functions
            .push(FunctionLowerer::new(&named, f, registry, &mut output.strings).lower()?),
        DefinitionKind::FunctionDefinition(f) => {
            output.declarations.push(declaration(&name, &f.decl))
        }
        DefinitionKind::FunctionDeclaration(f) => output.declarations.push(declaration(&name, f)),
        DefinitionKind::FunctionC(f) => output.declarations.push(c_declaration(&name, f)),
        _ => {}
    }
    Ok(())
}

fn specialize_block(
    block: &mut crate::ast::expressions::block::Block,
    substitutions: &HashMap<String, TypeID>,
) {
    for statement in &mut block.statements {
        match &mut statement.kind {
            crate::ast::statements::StatementKind::Expression(expression)
            | crate::ast::statements::StatementKind::Value(Some(expression))
            | crate::ast::statements::StatementKind::Return(Some(expression)) => {
                specialize_expression(expression, substitutions);
            }
            _ => {}
        }
    }
}

fn specialize_expression(
    expression: &mut crate::ast::expressions::Expression,
    substitutions: &HashMap<String, TypeID>,
) {
    if let Some(ty) = &mut expression.ret_ty {
        *ty = ty.substitute_templates(substitutions);
    }
    if let crate::ast::expressions::ExpressionKind::TraitCall(call) = expression.kind.as_mut() {
        call.self_ = call.self_.substitute_templates(substitutions);
        for parameter in &mut call.params {
            specialize_expression(parameter, substitutions);
        }
    }
    if let crate::ast::expressions::ExpressionKind::Intrinsic(intrinsic) = expression.kind.as_mut()
    {
        for parameter in &mut intrinsic.parameters {
            specialize_expression(parameter, substitutions);
        }
    }
}

fn mangle_trait_method(
    trait_name: &QualifiedName,
    method: &str,
    receiver: Option<&TypeID>,
) -> QualifiedName {
    let mut result = trait_name.clone();
    if let Some(segment) = result.v.last_mut() {
        if let Some(ty) = receiver.or_else(|| segment.template_spec.first()) {
            let type_name = match &ty.kind {
                TypeIDKind::Pointer(inner)
                | TypeIDKind::MutablePointer(inner)
                | TypeIDKind::Reference(inner)
                | TypeIDKind::MutableReference(inner) => format!("_PTR_{}", type_mangle(inner)),
                _ => type_mangle(ty),
            };
            let interface = segment.ident.clone();
            let args = segment
                .template_spec
                .iter()
                .map(|arg| {
                    let text = type_mangle(arg);
                    format!("T{}{}", text.len(), text)
                })
                .collect::<String>();
            segment.ident = format!(
                "_NBT{}{}I{}{}{}",
                type_name.len(),
                type_name,
                interface.len(),
                interface,
                args
            );
            segment.template_spec.clear();
        }
    }
    result.add_segment(method);
    result
}

fn contains_template(ty: &TypeID) -> bool {
    match &ty.kind {
        TypeIDKind::Template(_) | TypeIDKind::SelfT => true,
        TypeIDKind::Pointer(x)
        | TypeIDKind::MutablePointer(x)
        | TypeIDKind::Reference(x)
        | TypeIDKind::MutableReference(x) => contains_template(x),
        _ => false,
    }
}

fn substitute_trait_path(
    path: &QualifiedName,
    substitutions: &HashMap<String, TypeID>,
) -> QualifiedName {
    let mut result = path.clone();
    for segment in &mut result.v {
        for argument in &mut segment.template_spec {
            *argument = argument.substitute_templates(substitutions);
        }
    }
    result
}

fn type_mangle(ty: &TypeID) -> String {
    match &ty.kind {
        TypeIDKind::Pointer(inner)
        | TypeIDKind::MutablePointer(inner)
        | TypeIDKind::Reference(inner)
        | TypeIDKind::MutableReference(inner) => format!("_PTR_{}", type_mangle(inner)),
        _ => ty.to_string(),
    }
}

fn collect_impl_definition(
    def: &Definition,
    owner: &QualifiedName,
    registry: &TypeRegistry,
    output: &mut ir::Module,
    bodies: bool,
) -> Result<()> {
    let Some(method) = def.name.last() else {
        return Ok(());
    };
    let name = owner.joined(method.ident.clone());
    let mut named = def.clone();
    named.name = name.clone();
    match &named.kind {
        DefinitionKind::FunctionDefinition(f) if bodies => output.functions.push(
            FunctionLowerer::new(&named, f, registry, &mut output.strings)
                .lower()
                .with_context(|| format!("lowering core/impl function {name}"))?,
        ),
        DefinitionKind::FunctionDefinition(f) => {
            output.declarations.push(declaration(&name, &f.decl))
        }
        DefinitionKind::FunctionDeclaration(f) => output.declarations.push(declaration(&name, f)),
        DefinitionKind::FunctionC(f) => output.declarations.push(c_declaration(&name, f)),
        _ => {}
    }
    Ok(())
}

fn declaration(name: &QualifiedName, f: &AstDeclaration) -> FunctionDeclaration {
    FunctionDeclaration {
        name: name.clone(),
        params: f.parameters.iter().map(|(_, ty)| ty.clone()).collect(),
        return_type: f.return_ty.clone().unwrap_or_else(TypeID::void),
        variadic: f.varidic,
    }
}

fn c_declaration(name: &QualifiedName, f: &FunctionC) -> FunctionDeclaration {
    FunctionDeclaration {
        name: name.clone(),
        params: f.parameters.iter().map(|(_, ty)| ty.clone()).collect(),
        return_type: f.return_ty.clone().unwrap_or_else(TypeID::void),
        variadic: f.varidic,
    }
}

struct FunctionLowerer<'a> {
    def: &'a Definition,
    ast: &'a FunctionDefinition,
    registry: &'a TypeRegistry,
    strings: &'a mut Vec<Vec<u8>>,
    params: Vec<SlotID>,
    slots: Vec<Slot>,
    variables: Vec<SourceVariable>,
    blocks: Vec<PendingBlock>,
    current: BlockID,
    bindings: Vec<HashMap<String, SlotID>>,
    loops: Vec<LoopTargets>,
}

struct PendingBlock {
    name: Option<String>,
    instructions: Vec<Instruction>,
    terminator: Option<Terminator>,
}

struct LoopTargets {
    label: Option<String>,
    continue_block: BlockID,
    break_block: BlockID,
}

impl<'a> FunctionLowerer<'a> {
    fn new(
        def: &'a Definition,
        ast: &'a FunctionDefinition,
        registry: &'a TypeRegistry,
        strings: &'a mut Vec<Vec<u8>>,
    ) -> Self {
        let mut scope = HashMap::new();
        let mut slots = Vec::new();
        let mut variables = Vec::new();
        let params = ast
            .decl
            .parameters
            .iter()
            .enumerate()
            .map(|(i, (name, ty))| {
                let id = SlotID(i);
                scope.insert(name.clone(), id);
                slots.push(Slot {
                    id,
                    name: Some(name.clone()),
                    ty: ty.clone(),
                });
                variables.push(SourceVariable {
                    name: name.clone(),
                    slot: id,
                    ty: ty.clone(),
                    mutable: false,
                    declared_in: BlockID(0),
                    parameter: true,
                });
                id
            })
            .collect();
        Self {
            def,
            ast,
            registry,
            strings,
            params,
            slots,
            variables,
            blocks: vec![PendingBlock {
                name: Some("entry".into()),
                instructions: vec![],
                terminator: None,
            }],
            current: BlockID(0),
            bindings: vec![scope],
            loops: vec![],
        }
    }

    fn lower(mut self) -> Result<Function> {
        for statement in &self.ast.body.statements {
            if self.is_terminated() {
                break;
            }
            self.statement(statement)?;
        }
        if !self.is_terminated() {
            if self.ast.decl.return_ty.clone().unwrap_or_else(TypeID::void) != TypeID::void() {
                bail!(
                    "function `{}` can reach its end without returning",
                    self.def.name
                );
            }
            self.terminate(Terminator::Return(None));
        }
        let blocks = self
            .blocks
            .into_iter()
            .enumerate()
            .map(|(id, block)| BasicBlock {
                id: BlockID(id),
                name: block.name,
                instructions: block.instructions,
                terminator: block.terminator.unwrap_or(Terminator::Unreachable),
            })
            .collect();
        Ok(Function {
            decl: declaration(&self.def.name, &self.ast.decl),
            params: self.params,
            slots: self.slots,
            variables: self.variables,
            entry: BlockID(0),
            blocks,
        })
    }

    fn statement(&mut self, statement: &Statement) -> Result<Option<Value>> {
        match &statement.kind {
            StatementKind::Definition(def) => {
                self.local(def)?;
                Ok(None)
            }
            StatementKind::Expression(e) => self.expression(e),
            StatementKind::Return(e) => {
                let value = e.as_ref().map(|e| self.value(e)).transpose()?;
                self.terminate(Terminator::Return(value));
                Ok(None)
            }
            StatementKind::Value(e) => e.as_ref().map(|e| self.value(e)).transpose(),
            StatementKind::Import(_) | StatementKind::Use(_) => Ok(None),
            StatementKind::Break(label) => {
                let target = self
                    .loops
                    .iter()
                    .rev()
                    .find(|targets| label.is_none() || targets.label == *label)
                    .map(|targets| targets.break_block)
                    .context("break used outside a matching loop")?;
                self.terminate(Terminator::Jump(target));
                Ok(None)
            }
            StatementKind::Continue => {
                let target = self
                    .loops
                    .last()
                    .map(|targets| targets.continue_block)
                    .context("continue used outside a loop")?;
                self.terminate(Terminator::Jump(target));
                Ok(None)
            }
        }
    }

    fn local(&mut self, def: &Definition) -> Result<()> {
        let DefinitionKind::Variable(var) = &def.kind else {
            bail!("unsupported local definition")
        };
        let value = self.value(&var.value)?;
        let ty = var.ty.clone().context("validated local has no type")?;
        let name = def.name.last().context("local has no name")?.ident.clone();
        let id = self.new_slot(Some(name.clone()), ty.clone());
        self.variables.push(SourceVariable {
            name: name.clone(),
            slot: id,
            ty,
            mutable: var.mutable,
            declared_in: self.current,
            parameter: false,
        });
        self.emit_instruction(Instruction::Store {
            destination: Place::Slot(id),
            value,
        });
        self.bindings.last_mut().unwrap().insert(name, id);
        Ok(())
    }

    fn expression(&mut self, expression: &Expression) -> Result<Option<Value>> {
        let result = match &*expression.kind {
            ExpressionKind::Literal(lit) => self.literal(lit, expression)?,
            ExpressionKind::Identifier(name) => self.identifier(name)?,
            ExpressionKind::MemberAccess(access) => {
                let place = self.member_place(access)?;
                self.emit(ty(expression)?, ValueKind::Load(place))
            }
            ExpressionKind::Assignment(to, from) => {
                let destination = self.place(to)?;
                let value = self.value(from)?;
                self.emit_instruction(Instruction::Store {
                    destination,
                    value: value.clone(),
                });
                value
            }
            ExpressionKind::Call(call) => {
                let arguments = call
                    .parameters
                    .iter()
                    .map(|e| self.value(e))
                    .collect::<Result<_>>()?;
                let target = match &*call.called.kind {
                    ExpressionKind::Identifier(name) => CallTarget::Direct(name.clone()),
                    ExpressionKind::Associated(owner, member) => {
                        let TypeIDKind::Named(owner) = &owner.kind else {
                            bail!("associated call owner `{owner}` is not a named type")
                        };
                        let method = member
                            .last()
                            .ok_or_else(|| anyhow::anyhow!("associated call has no method name"))?;
                        CallTarget::Direct(owner.joined(method.clone()))
                    }
                    _ => match self.value(&call.called)? {
                        Value::Slot(id) => CallTarget::Indirect(id),
                        _ => bail!("indirect call target is not stored in a slot"),
                    },
                };
                self.emit(ty(expression)?, ValueKind::Call { target, arguments })
            }
            ExpressionKind::Intrinsic(i) if i.kind == IntrinsicKind::Deref => {
                let Value::Slot(id) = self.value(&i.parameters[0])? else {
                    bail!("invalid dereference")
                };
                self.emit(ty(expression)?, ValueKind::Load(Place::Address(id)))
            }
            ExpressionKind::Intrinsic(i) => {
                let arguments = i
                    .parameters
                    .iter()
                    .map(|e| self.value(e))
                    .collect::<Result<_>>()?;
                self.emit(
                    ty(expression)?,
                    ValueKind::Call {
                        target: CallTarget::Intrinsic(intrinsic(&i.kind)?),
                        arguments,
                    },
                )
            }
            ExpressionKind::Casting(value, target) => {
                let value = self.value(value)?;
                self.emit(
                    target.clone(),
                    ValueKind::Cast {
                        value,
                        target: target.clone(),
                    },
                )
            }
            ExpressionKind::Reference(reference) => {
                let place = self.place(&reference.operand)?;
                self.emit(ty(expression)?, ValueKind::AddressOf(place))
            }
            ExpressionKind::StructInit(init) => {
                let fields = match &self.registry.type_data(&init.id).shape.kind {
                    TypeKind::Struct(structure) => structure
                        .members
                        .iter()
                        .map(|(name, _)| name.clone())
                        .collect::<Vec<_>>(),
                    other => bail!(
                        "cannot initialize non-struct type `{}` ({other:?})",
                        init.id
                    ),
                };
                let members = fields
                    .iter()
                    .map(|field| {
                        let (_, expression) = init
                            .params
                            .iter()
                            .find(|(name, _)| name == field)
                            .with_context(|| {
                                format!("missing field `{field}` in `{}` initializer", init.id)
                            })?;
                        self.value(expression)
                    })
                    .collect::<Result<_>>()?;
                self.emit(
                    init.id.clone(),
                    ValueKind::Aggregate {
                        ty: init.id.clone(),
                        members,
                    },
                )
            }
            ExpressionKind::Block(block) => {
                self.bindings.push(HashMap::new());
                let mut result = None;
                for statement in &block.statements {
                    if self.is_terminated() {
                        break;
                    }
                    result = self.statement(statement)?;
                }
                self.bindings.pop();
                return Ok(result);
            }
            ExpressionKind::If(conditional) => return self.conditional(conditional),
            ExpressionKind::Loop(loop_) => return self.loop_expression(loop_),
            ExpressionKind::While(while_) => return self.while_expression(while_),
            ExpressionKind::TraitCall(call) => {
                let arguments = call
                    .params
                    .iter()
                    .map(|argument| self.value(argument))
                    .collect::<Result<_>>()?;
                let receiver_ty = call.params.first().map(|p| ty(p)).transpose()?;
                let target = CallTarget::Direct(mangle_trait_method(
                    &call.trait_name,
                    &call.method,
                    receiver_ty.as_ref(),
                ));
                self.emit(ty(expression)?, ValueKind::Call { target, arguments })
            }
            other => bail!("lowering is not implemented for `{other}`"),
        };
        Ok(Some(result))
    }

    fn value(&mut self, e: &Expression) -> Result<Value> {
        self.expression(e)?
            .with_context(|| format!("`{e}` does not produce a value"))
    }

    fn conditional(
        &mut self,
        conditional: &crate::ast::expressions::conditional::Conditional,
    ) -> Result<Option<Value>> {
        let condition = self.value(&conditional.condition)?;
        let then_block = self.generated_block("if.then");
        let else_block = self.generated_block("if.else");
        let join_block = self.generated_block("if.join");
        self.terminate(Terminator::Branch {
            condition,
            then_block,
            else_block,
        });

        let result_type = conditional.then.ret_ty.clone().unwrap_or_else(TypeID::void);
        let result = if conditional.else_.is_some() && result_type != TypeID::void() {
            Some(self.new_slot(None, result_type))
        } else {
            None
        };

        self.switch_to(then_block);
        let then_value = self.expression(&conditional.then)?;
        if !self.is_terminated() {
            if let (Some(result), Some(value)) = (result, then_value) {
                self.emit_instruction(Instruction::Store {
                    destination: Place::Slot(result),
                    value,
                });
            }
            self.terminate(Terminator::Jump(join_block));
        }

        self.switch_to(else_block);
        let else_value = conditional
            .else_
            .as_ref()
            .map(|else_| self.expression(else_))
            .transpose()?
            .flatten();
        if !self.is_terminated() {
            if let (Some(result), Some(value)) = (result, else_value) {
                self.emit_instruction(Instruction::Store {
                    destination: Place::Slot(result),
                    value,
                });
            }
            self.terminate(Terminator::Jump(join_block));
        }

        self.switch_to(join_block);
        Ok(result.map(Value::Slot))
    }

    fn loop_expression(
        &mut self,
        loop_: &crate::ast::expressions::loops::LoopExpression,
    ) -> Result<Option<Value>> {
        let body = self.new_block(Some(
            loop_.label.clone().unwrap_or_else(|| "loop.body".into()),
        ));
        let exit = self.generated_block(
            &loop_
                .label
                .as_ref()
                .map(|label| format!("{label}.exit"))
                .unwrap_or_else(|| "loop.exit".into()),
        );
        self.terminate(Terminator::Jump(body));
        self.loops.push(LoopTargets {
            label: loop_.label.clone(),
            continue_block: body,
            break_block: exit,
        });
        self.switch_to(body);
        self.expression(&loop_.body)?;
        if !self.is_terminated() {
            self.terminate(Terminator::Jump(body));
        }
        self.loops.pop();
        self.switch_to(exit);
        Ok(None)
    }

    fn while_expression(
        &mut self,
        while_: &crate::ast::expressions::loops::WhileLoop,
    ) -> Result<Option<Value>> {
        let prefix = while_.label.as_deref().unwrap_or("while");
        let header = self.new_block(Some(prefix.into()));
        let body = self.generated_block(&format!("{prefix}.body"));
        let exit = self.generated_block(&format!("{prefix}.exit"));
        self.terminate(Terminator::Jump(header));

        self.switch_to(header);
        let condition = self.value(&while_.condition)?;
        self.terminate(Terminator::Branch {
            condition,
            then_block: body,
            else_block: exit,
        });

        self.loops.push(LoopTargets {
            label: while_.label.clone(),
            continue_block: header,
            break_block: exit,
        });
        self.switch_to(body);
        self.expression(&while_.then)?;
        if !self.is_terminated() {
            self.terminate(Terminator::Jump(header));
        }
        self.loops.pop();
        self.switch_to(exit);
        Ok(None)
    }

    fn place(&mut self, e: &Expression) -> Result<Place> {
        match &*e.kind {
            ExpressionKind::Identifier(name) => Ok(Place::Slot(self.binding(name)?)),
            ExpressionKind::MemberAccess(access) => self.member_place(access),
            ExpressionKind::Intrinsic(i) if i.kind == IntrinsicKind::Deref => {
                let Value::Slot(id) = self.value(&i.parameters[0])? else {
                    bail!("invalid dereference")
                };
                Ok(Place::Address(id))
            }
            _ => bail!("`{e}` is not a writable place"),
        }
    }

    fn member_place(
        &mut self,
        access: &crate::ast::expressions::member_access::MemberAccess,
    ) -> Result<Place> {
        let object_type = ty(&access.object)?;
        let type_data = self.registry.type_data(&object_type);
        let TypeKind::Struct(structure) = &type_data.shape.kind else {
            bail!(
                "cannot access member `{}` on non-struct type `{object_type}`",
                access.member.ident
            )
        };
        let field = structure
            .members
            .iter()
            .position(|(name, _)| name == &access.member.ident)
            .with_context(|| {
                format!(
                    "type `{object_type}` has no member `{}`",
                    access.member.ident
                )
            })?;

        let base = match self.place(&access.object) {
            Ok(place) => place,
            Err(_) => match self.value(&access.object)? {
                Value::Slot(slot) => Place::Slot(slot),
                _ => bail!("member base `{}` has no addressable storage", access.object),
            },
        };
        let address_type = TypeID::pointer(structure.members[field].1.clone());
        let Value::Slot(address) = self.emit(address_type, ValueKind::FieldAddress { base, field })
        else {
            unreachable!()
        };
        Ok(Place::Address(address))
    }

    fn binding(&self, name: &QualifiedName) -> Result<SlotID> {
        let name = &name.last().context("empty identifier")?.ident;
        self.bindings
            .iter()
            .rev()
            .find_map(|s| s.get(name))
            .cloned()
            .with_context(|| format!("unknown local `{name}`"))
    }

    fn identifier(&self, name: &QualifiedName) -> Result<Value> {
        match self.binding(name) {
            Ok(id) => Ok(Value::Slot(id)),
            Err(_) => Ok(Value::Function(name.clone())),
        }
    }

    fn literal(
        &mut self,
        lit: &crate::ast::expressions::literal::Literal,
        e: &Expression,
    ) -> Result<Value> {
        let ty = ty(e)?;
        Ok(match lit.info {
            LiteralInfo::Integer { .. }
                if lit.data.contains('.')
                    || matches!(&ty.kind, TypeIDKind::Primitive(PrimitiveTypeID::Float(_))) =>
            {
                Value::Float {
                    value: lit.data.parse()?,
                    ty,
                }
            }
            LiteralInfo::Integer { .. } => {
                let (positive, digits) = lit
                    .data
                    .strip_prefix('-')
                    .map_or((true, lit.data.as_str()), |d| (false, d));
                Value::Integer {
                    positive,
                    value: digits
                        .parse()
                        .with_context(|| format!("invalid integer literal `{}`", lit.data))?,
                    ty,
                }
            }
            LiteralInfo::Float { .. } => Value::Float {
                value: lit.data.parse()?,
                ty,
            },
            LiteralInfo::NullPointer => Value::Null(ty),
            LiteralInfo::String => {
                let id = StringID(self.strings.len());
                self.strings.push(lit.data.as_bytes().to_vec());
                Value::String(id)
            }
        })
    }

    fn emit(&mut self, ty: TypeID, operation: ValueKind) -> Value {
        let destination = self.new_slot(None, ty.clone());
        self.emit_instruction(Instruction::Assign {
            destination,
            ty,
            operation,
        });
        Value::Slot(destination)
    }

    fn new_slot(&mut self, name: Option<String>, ty: TypeID) -> SlotID {
        let id = SlotID(self.slots.len());
        self.slots.push(Slot { id, name, ty });
        id
    }

    fn new_block(&mut self, name: Option<String>) -> BlockID {
        let id = BlockID(self.blocks.len());
        self.blocks.push(PendingBlock {
            name,
            instructions: vec![],
            terminator: None,
        });
        id
    }

    fn generated_block(&mut self, role: &str) -> BlockID {
        let id = self.blocks.len();
        self.new_block(Some(format!("{role}.{id}")))
    }

    fn switch_to(&mut self, block: BlockID) {
        self.current = block;
    }

    fn emit_instruction(&mut self, instruction: Instruction) {
        assert!(!self.is_terminated());
        self.blocks[self.current.0].instructions.push(instruction);
    }

    fn terminate(&mut self, terminator: Terminator) {
        assert!(!self.is_terminated());
        self.blocks[self.current.0].terminator = Some(terminator);
    }

    fn is_terminated(&self) -> bool {
        self.blocks[self.current.0].terminator.is_some()
    }
}

fn ty(e: &Expression) -> Result<TypeID> {
    e.ret_ty
        .clone()
        .with_context(|| format!("validated expression `{e}` has no type"))
}

fn intrinsic(i: &IntrinsicKind) -> Result<ir::Intrinsic> {
    Ok(match i {
        IntrinsicKind::PrimitiveCoersion(t) => ir::Intrinsic::PrimitiveCoercion(t.clone()),
        IntrinsicKind::PtrCastring(t) => ir::Intrinsic::PointerCast(t.clone()),
        IntrinsicKind::Copy => ir::Intrinsic::Copy,
        IntrinsicKind::IndexPtr => ir::Intrinsic::IndexPointer,
        IntrinsicKind::Neg => ir::Intrinsic::Negate,
        IntrinsicKind::Add => ir::Intrinsic::Add,
        IntrinsicKind::Sub => ir::Intrinsic::Subtract,
        IntrinsicKind::Mul => ir::Intrinsic::Multiply,
        IntrinsicKind::Div => ir::Intrinsic::Divide,
        IntrinsicKind::Mod => ir::Intrinsic::Remainder,
        IntrinsicKind::Eq => ir::Intrinsic::Equal,
        IntrinsicKind::NEq => ir::Intrinsic::NotEqual,
        IntrinsicKind::Les => ir::Intrinsic::LessThan,
        IntrinsicKind::LEq => ir::Intrinsic::LessThanOrEqual,
        IntrinsicKind::Gre => ir::Intrinsic::GreaterThan,
        IntrinsicKind::GEq => ir::Intrinsic::GreaterThanOrEqual,
        IntrinsicKind::Deref => bail!("deref is lowered to a load"),
    })
}
