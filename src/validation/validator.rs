use std::collections::{HashMap, HashSet};

use crate::{
    ast::{
        Definition, DefinitionKind,
        expressions::{
            Expression, ExpressionKind,
            call::Call,
            operations::{BinaryOperator, UnaryOperator},
        },
        function::FunctionDefinition,
        module::Module,
        project::Project,
        traits::Trait,
    },
    general::{
        naming::QualifiedName,
        types::{
            typeid::{FunctionType, TypeID, TypeIDKind},
            typeshape::TypeShape,
        },
    },
    validation::clib::CCache,
};

/**
bare bones type information, that only exists to make sure that the code is type safe
will be a pain in the ass later cuz I didn't take into account templates
 */
#[derive(Debug, Clone)]
struct TypeData {
    shape: TypeShape,
    methods: HashMap<String, FunctionType>,
    traits: HashSet<QualifiedName>,
}

impl TypeData {
    pub fn new(shape: TypeShape) -> TypeData {
        return TypeData {
            shape,
            methods: HashMap::new(),
            traits: HashSet::new(),
        };
    }

    pub fn generate_int(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::int_p(prec),
            methods: HashMap::new(),
            traits: HashSet::new(),
        };
    }

    pub fn generate_uint(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::uint_p(prec),
            methods: HashMap::new(),
            traits: HashSet::new(),
        };
    }

    pub fn generate_float(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::float_p(prec),
            methods: HashMap::new(),
            traits: HashSet::new(),
        };
    }
}

#[derive(Default, Debug)]
struct TypeRegistry {
    types: HashMap<TypeID, TypeData>,
}

impl TypeRegistry {
    pub fn type_data(&self, id: &TypeID) -> TypeData {
        if let Some(ty_data) = self.types.get(id).clone() {
            let mut ty_data = ty_data.clone();
            // should probably cache this bullshit lmao
            if let Some(template_ty_data) = &self.types.get(&id.to_tempalte_like()) {
                for trait_ in &template_ty_data.traits {
                    ty_data.traits.insert(trait_.clone());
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
    pub fn register_global(&mut self) {}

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

#[derive(Default, Debug)]
pub struct Validator {
    ty_registry: TypeRegistry,
    trait_registry: HashMap<QualifiedName, Trait>,
    scope: Scope,
    current_namespace: QualifiedName,
    current_imports: Vec<QualifiedName>,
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

    fn resolve_type_id(&self, ty: &mut TypeID) -> anyhow::Result<()> {
        match &mut ty.kind {
            TypeIDKind::Named(name) => *name = self.resolve_type_name(name)?,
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
            _ => {}
        }
        Ok(())
    }

    fn resolve_imported_name(path: &QualifiedName, module: &Module) -> QualifiedName {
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
            .map(|import| import.path.clone())
            .unwrap_or_else(|| path.clone())
    }

    fn register_module(&mut self, module: &Module) -> anyhow::Result<()> {
        for definition in &module.definitions {
            match &definition.kind {
                DefinitionKind::Module(child) => self.register_module(child)?,
                DefinitionKind::Trait(trait_) => {
                    self.trait_registry
                        .insert(definition.name.clone(), trait_.clone());
                }
                DefinitionKind::Type(type_shape) => {
                    self.ty_registry.types.insert(
                        TypeID::named(definition.name.clone()),
                        TypeData {
                            shape: type_shape.clone(),
                            methods: HashMap::new(),
                            traits: HashSet::new(),
                        },
                    );
                }
                _ => self.register_global_definition(definition)?,
            }
        }

        for implementation in &module.trait_impls {
            let trait_name = Self::resolve_imported_name(&implementation.trait_path, module);
            if !self.trait_registry.contains_key(&trait_name) {
                anyhow::bail!("implementation refers to unknown trait: {trait_name}");
            }

            let type_data = self
                .ty_registry
                .types
                .get_mut(&implementation.target)
                .ok_or_else(|| {
                    anyhow::anyhow!(
                        "implementation target is not registered: {}",
                        implementation.target
                    )
                })?;
            type_data.traits.insert(trait_name);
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
        v.ty_registry.types.insert(
            TypeID::bool(),
            TypeData {
                shape: TypeShape::bool(),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        // template like register
        // this is so ass
        // TODO: simplify this bullshit
        v.ty_registry.types.insert(
            TypeID::template(Vec::new()),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        v.ty_registry.types.insert(
            TypeID::array(TypeID::template(Vec::new())),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        v.ty_registry.types.insert(
            TypeID::pointer(TypeID::template(Vec::new())),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        v.ty_registry.types.insert(
            TypeID::mutable_pointer(TypeID::template(Vec::new())),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        v.ty_registry.types.insert(
            TypeID::reference(TypeID::template(Vec::new())),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        v.ty_registry.types.insert(
            TypeID::mutable_reference(TypeID::template(Vec::new())),
            TypeData {
                shape: TypeShape::template(Vec::new()),
                methods: HashMap::new(),
                traits: HashSet::from_iter([]),
            },
        );

        return v;
    }

    fn process_expression(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        if exp.ret_ty.is_some() {
            return Ok(());
        }
        // *exp = exp.simple_desugar();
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
                    // no it must not lmao
                } else {
                    let mut trait_name = id.clone();
                    trait_name.pop();
                    let method_name = id.v.last().unwrap().ident.clone();
                    let trait_ = self
                        .trait_registry
                        .get(&trait_name)
                        .expect(&format!("couldn't find trait: '{trait_name}'"));
                    let method = trait_.functions.get(&method_name).unwrap();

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
                use crate::ast::statements::Statement as ST;
                self.scope.push_scope();
                for stmt in &mut block.statements {
                    match stmt {
                        ST::Definition(def) => self.process_definition(def)?,
                        ST::Expression(exp) => self.process_expression(exp)?,
                        _ => {}
                    }
                }
                self.scope.pop_scope();
                match block.statements.last_mut() {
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
            EK::UnaryOperation(oper) => {
                self.process_expression(&mut oper.operand)?;
                let operand_ty = oper.operand.ret_ty.clone().unwrap();
                match oper.operator {
                    // special unary case
                    UnaryOperator::Ref => TypeID::reference(operand_ty),
                    _ => {
                        let ty_data = &self.ty_registry.type_data(&operand_ty);
                        let operator = oper.operator.into_operation_call();
                        // shitty mapping from operator to the trait lmao
                        let oper_name =
                            QualifiedName::from(format!("core::traits::{}", operator.get(0).ident));

                        if ty_data.traits.get(&oper_name).is_none() {
                            anyhow::bail!("{operand_ty} does not implement: {oper_name}",);
                        }
                        let trait_ = &self.trait_registry[&oper_name];
                        let ret_ty = trait_.functions[&operator.get(1).ident]
                            .return_ty
                            .clone()
                            .unwrap();
                        if ret_ty == TypeID::self_() {
                            operand_ty
                        } else {
                            ret_ty
                        }
                    }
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
                let oper_name =
                    QualifiedName::from(format!("core::traits::{}", operator.get(0).ident));

                if ty_data.traits.get(&oper_name).is_none() {
                    anyhow::bail!("{operand_ty} does not implement: {oper_name}",);
                }
                let trait_ = &self.trait_registry[&oper_name];
                let ret_ty = trait_
                    .functions
                    .get(&operator.get(1).ident)
                    .expect(&format!("could not find: {}", operator.get(1).ident))
                    .return_ty
                    .clone()
                    .unwrap();
                if ret_ty == TypeID::self_() {
                    operand_ty
                } else {
                    ret_ty
                }
            }
            EK::Assignment(a, b) => {
                self.process_expression(a)?;
                self.process_expression(b)?;
                if a.ret_ty.as_ref().unwrap() != b.ret_ty.as_ref().unwrap() {
                    anyhow::bail!(
                        "assigment {a} = {b} has different ret types {} {}",
                        a.ret_ty.as_ref().unwrap(),
                        b.ret_ty.as_ref().unwrap()
                    );
                };

                a.ret_ty.as_ref().unwrap().clone()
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
                for (_, ty) in &mut func.decl.parameters {
                    self.resolve_type_id(ty)?;
                }
                if let Some(return_ty) = &mut func.decl.return_ty {
                    self.resolve_type_id(return_ty)?;
                }
                self.scope.push_scope();
                let local_scope = self.scope.local.last_mut().unwrap();
                for (name, ty) in &func.decl.parameters {
                    local_scope.insert(name.into(), ty.clone());
                }

                use crate::ast::statements::Statement as ST;
                for stmt in &mut func.body.statements {
                    match stmt {
                        ST::Return(Some(exp)) => self.process_expression(exp)?,
                        ST::Return(None) => {}
                        ST::Definition(def) => {
                            self.process_definition(def)?;
                        }
                        ST::Expression(exp) => {
                            self.process_expression(exp)?;
                        }
                        _ => todo!(),
                    }
                }

                self.scope.pop_scope();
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
                let data = TypeData::new(ty_def.clone());
                self.ty_registry.types.insert(ty, data);
            }
            DK::FunctionDefinition(func) => {
                self.scope.global.insert(name, func.decl.into_type());
            }
            DK::FunctionC(func) => {
                self.scope.global.insert(name, func.into_type());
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
        for dependency in project.external_projects.values() {
            self.register_module(&dependency.root_module)?;
        }
        self.register_module(&project.root_module)?;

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

        for def in &mut project.root_module.definitions {
            self.process_definition(def)?;
        }

        return Ok(());
    }
}
