use std::collections::{HashMap, HashSet};

use crate::{
    ast::{
        Definition,
        expressions::{
            Expression, ExpressionKind,
            call::Call,
            operations::{BinaryOperator, UnaryOperator},
        },
        function::{FunctionDeclaration, FunctionDefinition},
        project::Project,
        traits::Trait,
    },
    general::{
        naming::QualifiedName,
        types::{
            typeid::{FunctionType, TypeID},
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

    pub fn generate_arithmetic_traits() -> HashSet<QualifiedName> {
        return HashSet::from_iter([
            QualifiedName::from("core::ops::Add"),
            QualifiedName::from("core::ops::Sub"),
            QualifiedName::from("core::ops::Mul"),
            QualifiedName::from("core::ops::Div"),
            QualifiedName::from("core::ops::Mod"),
            QualifiedName::from("core::ops::Neg"),
            QualifiedName::from("core::ops::Eq"),
            QualifiedName::from("core::ops::Neq"),
            QualifiedName::from("core::ops::Leq"),
            QualifiedName::from("core::ops::Geq"),
            QualifiedName::from("core::ops::Le"),
            QualifiedName::from("core::ops::Ge"),
        ]);
    }

    pub fn generate_int(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::int_p(prec),
            methods: HashMap::new(),
            traits: Self::generate_arithmetic_traits(),
        };
    }

    pub fn generate_uint(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::uint_p(prec),
            methods: HashMap::new(),
            traits: Self::generate_arithmetic_traits(),
        };
    }

    pub fn generate_float(prec: usize) -> TypeData {
        return TypeData {
            shape: TypeShape::float_p(prec),
            methods: HashMap::new(),
            traits: Self::generate_arithmetic_traits(),
        };
    }
}

#[derive(Default)]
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

    pub fn register_local(&mut self, name: &String, ty: TypeID) {
        self.local
            .last_mut()
            .unwrap()
            .insert(QualifiedName::from(name.clone()), ty);
    }

    pub fn push_scope(&mut self) {
        self.local.push(HashMap::new());
    }

    pub fn pop_scope(&mut self) {
        self.local.pop();
    }
}

#[derive(Default)]
pub struct Validator {
    ty_registry: TypeRegistry,
    trait_registry: HashMap<QualifiedName, Trait>,
    scope: Scope,
}

impl Validator {
    // --- begin fuckass trait definitions ---
    fn generate_unary_operation<S: ToString>(name: S, return_ty: TypeID) -> Trait {
        let name = name.to_string();
        let mut t = Trait {
            functions: HashMap::new(),
        };
        t.functions.insert(
            name,
            FunctionDeclaration {
                constant: false,
                return_ty: Some(return_ty),
                parameters: vec![("self".to_string(), TypeID::self_())],
            },
        );

        return t;
    }

    fn generate_binary_operation<S: ToString>(name: S, return_ty: TypeID) -> Trait {
        let name = name.to_string();
        let mut t = Trait {
            functions: HashMap::new(),
        };
        t.functions.insert(
            name,
            FunctionDeclaration {
                constant: false,
                return_ty: Some(return_ty),
                parameters: vec![
                    ("self".to_string(), TypeID::self_()),
                    ("other".to_string(), TypeID::self_()),
                ],
            },
        );

        return t;
    }

    fn generate_unary_arithmetic_operation<S: ToString>(name: S) -> Trait {
        return Self::generate_unary_operation(name, TypeID::bool());
    }

    fn generate_binary_arithmetic_operation<S: ToString>(name: S) -> Trait {
        return Self::generate_binary_operation(name, TypeID::self_());
    }

    fn generate_binary_arithmetic_operations() -> HashMap<String, Trait> {
        return HashMap::from_iter([
            (
                "Add".to_string(),
                Self::generate_binary_arithmetic_operation("add"),
            ),
            (
                "Sub".to_string(),
                Self::generate_binary_arithmetic_operation("sub"),
            ),
            (
                "Mul".to_string(),
                Self::generate_binary_arithmetic_operation("mul"),
            ),
            (
                "Div".to_string(),
                Self::generate_binary_arithmetic_operation("div"),
            ),
            (
                "Mod".to_string(),
                Self::generate_binary_arithmetic_operation("mod"),
            ),
        ]);
    }

    fn generate_unary_arithmetic_operations() -> HashMap<String, Trait> {
        return HashMap::from_iter([
            (
                "Neg".to_string(),
                Self::generate_unary_arithmetic_operation("neg"),
            ),
            (
                "Inc".to_string(),
                Self::generate_unary_arithmetic_operation("inc"),
            ),
            (
                "Dec".to_string(),
                Self::generate_unary_arithmetic_operation("dec"),
            ),
        ]);
    }

    fn generate_binary_boolean_operations() -> HashMap<String, Trait> {
        return HashMap::from_iter([
            (
                "Eq".to_string(),
                Self::generate_binary_operation("eq", TypeID::bool()),
            ),
            (
                "LEq".to_string(),
                Self::generate_binary_operation("leq", TypeID::bool()),
            ),
            (
                "GEq".to_string(),
                Self::generate_binary_operation("geq", TypeID::bool()),
            ),
            (
                "Les".to_string(),
                Self::generate_binary_operation("les", TypeID::bool()),
            ),
            (
                "Gre".to_string(),
                Self::generate_binary_operation("gre", TypeID::bool()),
            ),
        ]);
    }

    fn generate_unary_boolean_operations() -> HashMap<String, Trait> {
        return HashMap::from_iter([(
            "Not".to_string(),
            Self::generate_unary_operation("not", TypeID::bool()),
        )]);
    }
    // --- end fuckass trait definitions ---

    pub fn new() -> Validator {
        let mut v = Validator::default();
        // register the operator traits
        for (name, trait_) in Self::generate_unary_arithmetic_operations() {
            v.trait_registry
                .insert(QualifiedName::from(format!("core::ops::{name}")), trait_);
        }

        for (name, trait_) in Self::generate_binary_arithmetic_operations() {
            v.trait_registry
                .insert(QualifiedName::from(format!("core::ops::{name}")), trait_);
        }

        for (name, trait_) in Self::generate_unary_boolean_operations() {
            v.trait_registry
                .insert(QualifiedName::from(format!("core::ops::{name}")), trait_);
        }

        for (name, trait_) in Self::generate_binary_boolean_operations() {
            v.trait_registry
                .insert(QualifiedName::from(format!("core::ops::{name}")), trait_);
        }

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
                let ty_id = TypeID::named(init.ident.clone());
                if !self.ty_registry.types.contains_key(&ty_id) {
                    todo!();
                }
                ty_id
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
                            QualifiedName::from(format!("core::ops::{}", operator.get(0).ident));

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
                    QualifiedName::from(format!("core::ops::{}", operator.get(0).ident));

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
            td => todo!("{td:?}"),
        });

        return Ok(());
    }

    fn process_definition(&mut self, def: &mut Definition) -> anyhow::Result<()> {
        use crate::ast::DefinitionKind as DK;
        match &mut def.kind {
            DK::FunctionDefinition(func) => {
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
                self.process_expression(&mut var.value)?;
                if var.ty.is_none() {
                    var.ty = Some(var.value.ret_ty.clone().unwrap());
                }
                self.scope
                    .register_local(&def.name, var.ty.clone().unwrap());
            }
            // do nothing on types, they are handled by the registry
            DK::Type(_) => {}
            td => {
                todo!("{td:?}")
            }
        };
        return Ok(());
    }

    pub fn register_global_definition(&mut self, def: &Definition) -> anyhow::Result<()> {
        use crate::ast::DefinitionKind as DK;
        let name = def.name.clone().into();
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
            td => todo!("{td:?}"),
        }
        return Ok(());
    }

    pub fn process_project<'a>(
        &mut self,
        mut project: Project,
        ccache: &mut CCache<'a>,
    ) -> anyhow::Result<()> {
        for import in &project.root_module.imports {
            if import.c_import {
                let header = import.path.v[0].ident.clone();
                ccache.resolve_c_definitions(header)?;
                let def = ccache.get_definition(&import.path)?;
                self.register_global_definition(def)?;
            }
        }

        for def in &project.root_module.definitions {
            self.register_global_definition(def)?;
        }

        for def in &mut project.root_module.definitions {
            self.process_definition(def)?;
        }

        return Ok(());
    }
}
