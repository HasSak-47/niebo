pub mod clib;
pub mod ty_registry;

use std::collections::HashMap;

use crate::{
    ast::{
        Definition, DefinitionKind,
        expressions::{Expression, ValueKind, call::Call, intrinsic::IntrinsicKind},
        module::Module,
        project::Project,
    },
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{AssociatedTypeID, TypeID, TypeIDKind},
            typeshape::TypeShape,
        },
    },
    validation::{clib::CCache, ty_registry::*},
};

/**
 * probably should also handle traits :p
 */
#[derive(Default, Debug)]
struct Scope {
    global: HashMap<QualifiedName, TypeID>,
    local: Vec<HashMap<QualifiedName, TypeID>>,
}

impl Scope {
    pub fn get_symbol_ty(&self, name: &QualifiedName) -> anyhow::Result<TypeID> {
        for scope in self.local.iter().rev() {
            if scope.contains_key(name) {
                return Ok(scope.get(name).unwrap().clone());
            }
        }

        if self.global.contains_key(name) {
            return Ok(self.global.get(name).unwrap().clone());
        }

        anyhow::bail!("failed to find symbol: {name}\n{self:?}");
    }

    pub fn register_global(&mut self, name: &QualifiedName, ty: &TypeID) {
        self.global.insert(name.clone(), ty.clone());
    }

    pub fn register_local(&mut self, name: &QualifiedName, ty: TypeID) {
        self.local.last_mut().unwrap().insert(name.clone(), ty);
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
                /*
                Ok(data
                    .trait_data(trait_name)
                    .unwrap_or_else(|| {
                        panic!("ambiguous or missing trait implementation: {trait_name}")
                    })
                    .types[&ty.member.ident]
                    .clone())
                */
                todo!()
            }
            // should this be even reachable
            // who knows fucker
            None => {
                todo!()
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
    fn register_module(&mut self, module: &mut Module) -> anyhow::Result<()> {
        for definition in &mut module.definitions {
            match &mut definition.kind {
                DefinitionKind::Module(child) => self.register_module(child)?,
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

        // TODO: resolve associated types and separate them from the QualifiedName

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
            EK::Literal(_) => ValueKind::Value,
            EK::Intrinsic(_) => ValueKind::Value,
            EK::StructInit(_) => ValueKind::Value,
            EK::Call(_) => ValueKind::Value,
            EK::UnaryOperation(operation)
                if operation.operator
                    == crate::ast::expressions::operations::UnaryOperator::Deref =>
            {
                ValueKind::Place
            }
            EK::UnaryOperation(_) => ValueKind::Value,
            EK::Reference(_) => ValueKind::Value,
            EK::BinaryOperation(_) => ValueKind::Value,
            EK::Block(_) => ValueKind::Value,
            EK::If(_) => ValueKind::Value,
            EK::Loop(_) => ValueKind::Value,
            EK::While(_) => ValueKind::Value,
            EK::Assignment(_, _) => ValueKind::Value,
            EK::Casting(_, _) => ValueKind::Value,
            EK::TraitCall(_) => ValueKind::Value,

            td => todo!("{td:?}"),
        });

        return Ok(());
    }

    fn process_expression(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        self.process_expression_ty(exp)?;
        self.process_expression_value(exp)?;

        return Ok(());
    }

    fn process_expression_ty(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        if exp.ret_ty.is_some() {
            return Ok(());
        }
        use crate::ast::expressions::ExpressionKind as EK;
        exp.ret_ty = Some(match &mut *exp.kind {
            EK::Literal(lit) => {
                use crate::ast::expressions::literal::LiteralInfo as LI;
                match lit.info {
                    LI::Integer { .. } => TypeID::int(),
                    LI::String => TypeID::pointer(TypeID::uint_p(8)),
                    LI::Float { .. } => TypeID::float(),
                    LI::NullPointer => TypeID::pointer(TypeID::void()),
                }
            }
            EK::Identifier(id) => {
                if let Ok(ty) = self.scope.get_symbol_ty(id) {
                    ty
                    // if it cannot be found as a symbol it must be a trait definition + method
                    // no it may not lmao
                } else {
                    let mut trait_name = id.clone();
                    trait_name.pop();
                    let method_name = id.v.last().unwrap().ident.clone();
                    let trait_ = self
                        .ty_registry
                        .traits
                        .get(&trait_name)
                        .expect(&format!("couldn't find trait: '{trait_name}'"));
                    let _method = trait_.functions.get(&method_name).unwrap();

                    todo!()
                }
            }
            EK::StructInit(init) => {
                for param in &mut init.params {
                    self.process_expression(&mut param.1)?;
                }
                self.resolve_type_id(&mut init.id)?;
                if !self.ty_registry.types.contains_key(&init.id) {
                    anyhow::bail!("ty is not registered: {}", init.id);
                }
                init.id.clone()
            }
            EK::Call(Call { called, parameters }) => {
                self.process_expression(called)?;
                for param in parameters {
                    self.process_expression(param)?;
                }
                called.ret_ty.clone().unwrap_or(TypeID::void())
            }

            EK::Block(block) => {
                use crate::ast::statements::StatementKind as ST;
                self.scope.push_scope();
                for stmt in &mut block.statements {
                    match &mut stmt.kind {
                        ST::Definition(def) => self.process_definition(def)?,
                        ST::Expression(exp) => self.process_expression(exp)?,
                        _ => {}
                    }
                }
                self.scope.pop_scope();
                match block
                    .statements
                    .last_mut()
                    .map(|statement| &mut statement.kind)
                {
                    Some(ST::Value(Some(val))) => {
                        self.process_expression(val)?;
                        val.ret_ty.clone().unwrap()
                    }
                    _ => TypeID::void(),
                }
            }
            EK::Loop(loop_) => {
                self.process_expression(&mut loop_.body)?;
                loop_.body.ret_ty.clone().unwrap_or(TypeID::void())
            }
            EK::Casting(exp, ty_id) => {
                self.process_expression(exp)?;
                ty_id.clone()
            }
            EK::Reference(reference) => {
                self.process_expression(&mut reference.operand)?;
                let operand_ty = reference.operand.ret_ty.clone().unwrap();
                if reference.mutable {
                    TypeID::mutable_reference(operand_ty)
                } else {
                    TypeID::reference(operand_ty)
                }
            }
            EK::UnaryOperation(oper) => {
                self.process_expression(&mut oper.operand)?;
                let operand_ty = oper.operand.ret_ty.clone().unwrap();
                if oper.operator == crate::ast::expressions::operations::UnaryOperator::Deref {
                    match operand_ty.kind {
                        TypeIDKind::Pointer(inner)
                        | TypeIDKind::MutablePointer(inner)
                        | TypeIDKind::Reference(inner)
                        | TypeIDKind::MutableReference(inner) => *inner,
                        _ => anyhow::bail!("cannot dereference {operand_ty}"),
                    }
                } else {
                    let ty_data = &self.ty_registry.type_data(&operand_ty);
                    let operator = oper.operator.into_operation_call();
                    // shitty mapping from operator to the trait lmao
                    let oper_name =
                        QualifiedName::from(format!("core::traits::{}", operator.get(0).ident));

                    if ty_data.trait_data(&oper_name).is_none() {
                        anyhow::bail!("{operand_ty} does not implement: {oper_name}",);
                    }

                    /* quick and dirty patch to generate associated types for trait return types
                     */
                    let mut ret_ty = (*ty_data.trait_data(&oper_name).unwrap().methods
                        [&operator.get(1).ident]
                        .ret_ty)
                        .clone();

                    self.resolve_type_id(&mut ret_ty)?;
                    ret_ty
                }
            }
            EK::If(conditional) => {
                self.process_expression(&mut conditional.condition)?;
                self.process_expression(&mut conditional.then)?;
                if let Some(else_) = &mut conditional.else_ {
                    self.process_expression(else_)?;
                    assert!(conditional.then.ret_ty == else_.ret_ty);
                }

                conditional.condition.ret_ty.clone().unwrap()
            }
            EK::BinaryOperation(oper) => {
                self.process_expression(&mut oper.operands[0])?;
                self.process_expression(&mut oper.operands[1])?;

                let operand_ty = oper.operands[0].ret_ty.clone().unwrap();
                let ty_data = &self.ty_registry.type_data(&operand_ty);
                let operator = oper.operator.into_operation_call();
                // shitty mapping from operator to the trait lmao
                let mut oper_name =
                    QualifiedName::from(format!("core::traits::{}", operator.get(0).ident));
                if self
                    .ty_registry
                    .traits
                    .get(&oper_name)
                    .is_some_and(|trait_| !trait_.template.is_empty())
                {
                    oper_name
                        .v
                        .last_mut()
                        .unwrap()
                        .template_spec
                        .push(oper.operands[1].ret_ty.clone().unwrap());
                }

                if ty_data.trait_data(&oper_name).is_none() {
                    anyhow::bail!(
                        "{}: {}, {operand_ty} does not implement: {oper_name}",
                        exp.source.file.clone().unwrap().display(),
                        exp.source.line,
                    );
                }
                /* quick and dirty patch to generate associated types for trait return types */
                let trait_ = ty_data.trait_data(&oper_name).unwrap();
                let mut ret_ty = *trait_.methods[&operator.get(1).ident].ret_ty.clone();

                self.resolve_type_id(&mut ret_ty)?;
                ret_ty
            }
            EK::Assignment(a, b) => {
                self.process_expression(a)?;
                self.process_expression(b)?;
                if a.ret_ty.as_ref().unwrap() != b.ret_ty.as_ref().unwrap() {
                    anyhow::bail!(
                        "assigment {a} = {b} has different ret types '{}' != '{}'",
                        a.ret_ty.as_ref().unwrap(),
                        b.ret_ty.as_ref().unwrap()
                    );
                };

                a.ret_ty.as_ref().unwrap().clone()
            }
            EK::Intrinsic(intrinsic) => match &mut intrinsic.kind {
                IntrinsicKind::Copy => {
                    self.process_expression(intrinsic.parameters.get_mut(0).unwrap())?;
                    intrinsic.parameters[0].clone().ret_ty.unwrap()
                }
                IntrinsicKind::NegI { prec }
                | IntrinsicKind::AddI { prec }
                | IntrinsicKind::SubI { prec }
                | IntrinsicKind::MulI { prec }
                | IntrinsicKind::DivI { prec }
                | IntrinsicKind::ModI { prec } => TypeID::int_p(*prec),

                IntrinsicKind::EqI { .. }
                | IntrinsicKind::NEqI { .. }
                | IntrinsicKind::LEqI { .. }
                | IntrinsicKind::GEqI { .. }
                | IntrinsicKind::LesI { .. }
                | IntrinsicKind::GreI { .. } => TypeID::bool(),

                IntrinsicKind::NegU { prec }
                | IntrinsicKind::AddU { prec }
                | IntrinsicKind::SubU { prec }
                | IntrinsicKind::MulU { prec }
                | IntrinsicKind::DivU { prec }
                | IntrinsicKind::ModU { prec } => TypeID::uint_p(*prec),

                IntrinsicKind::EqU { .. }
                | IntrinsicKind::NEqU { .. }
                | IntrinsicKind::LEqU { .. }
                | IntrinsicKind::GEqU { .. }
                | IntrinsicKind::LesU { .. }
                | IntrinsicKind::GreU { .. } => TypeID::bool(),

                IntrinsicKind::NegF { prec }
                | IntrinsicKind::AddF { prec }
                | IntrinsicKind::SubF { prec }
                | IntrinsicKind::MulF { prec }
                | IntrinsicKind::DivF { prec } => TypeID::float_p(*prec),

                IntrinsicKind::EqF { .. }
                | IntrinsicKind::NEqF { .. }
                | IntrinsicKind::LEqF { .. }
                | IntrinsicKind::GEqF { .. }
                | IntrinsicKind::LesF { .. }
                | IntrinsicKind::GreF { .. } => TypeID::bool(),
                td => todo!("{td:?}"),
            },
            EK::While(while_) => {
                self.process_expression(&mut while_.condition)?;
                self.process_expression(&mut while_.then)?;

                while_.condition.ret_ty.clone().unwrap()
            }
            EK::TraitCall(call) => {
                for exp in &mut call.params {
                    self.process_expression(exp)?;
                }
                self.ty_registry.determine_type_of_trait_call(call);
                let ret_ty = *self
                    .ty_registry
                    .type_data(&call.self_)
                    .trait_data(&call.trait_name)
                    .unwrap()
                    .methods
                    .get(&call.method)
                    .unwrap()
                    .ret_ty
                    .clone();
                ret_ty
            }

            td => todo!("{td:?}"),
        });

        return Ok(());
    }

    fn process_definition(&mut self, def: &mut Definition) -> anyhow::Result<()> {
        use crate::ast::DefinitionKind as DK;
        let definition_name = def.name.clone();
        match &mut def.kind {
            DK::FunctionDefinition(func) => {
                self.templ_scope.push_scope(func.decl.template.clone());
                let result: anyhow::Result<()> = (|| {
                    for (_, ty) in &mut func.decl.parameters {
                        self.resolve_type_id(ty)?;
                    }
                    if let Some(return_ty) = &mut func.decl.return_ty {
                        self.resolve_type_id(return_ty)?;
                    }
                    self.scope.push_scope();
                    let result: anyhow::Result<()> = (|| {
                        let local_scope = self.scope.local.last_mut().unwrap();
                        for (name, ty) in &func.decl.parameters {
                            local_scope.insert(name.into(), ty.clone());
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
                        Ok(())
                    })();
                    self.scope.pop_scope();
                    result
                })();
                self.templ_scope.pop_scope();
                result?;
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
            DK::Type(ty_def) => {
                let ty = TypeID::named(name);
                self.ty_registry.register_type(ty, ty_def.clone());
            }
            DK::FunctionDefinition(func) => {
                self.scope.register_global(&name, &func.decl.into_type());
            }
            DK::FunctionC(func) => {
                self.scope.register_global(&name, &func.into_type());
            }
            DK::Trait(_) | DK::Module(_) => {}
            td => todo!("{td:?}"),
        }
        return Ok(());
    }

    pub fn process_project<'a>(
        &mut self,
        mut project: Project,
        ccache: &mut CCache<'a>,
    ) -> anyhow::Result<()> {
        for dependency in project.external_projects.values_mut() {
            self.register_module(&mut dependency.root_module)?;
        }
        self.register_module(&mut project.root_module)?;

        self.current_namespace = QualifiedName::from(project.name.clone());
        self.current_imports = project
            .root_module
            .imports
            .iter()
            .filter(|import| !import.c_import)
            .map(|import| import.path.clone())
            .collect();

        // TODO: Resolve associated expressions and types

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
        for def in &mut project.root_module.definitions {
            self.process_definition(def)?;
        }

        return Ok(());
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

        validator.register_module(&mut module)?;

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
