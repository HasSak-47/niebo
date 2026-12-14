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
    general::{
        naming::QualifiedName,
        types::{
            templates::TemplateRes,
            typeid::{AssociatedTypeID, TypeID, TypeIDKind},
            typeshape::{TypeKind, TypeShape},
        },
    },
    ir::generator::IRGenerator,
    validation::{Validator, clib::CCache, ty_registry::*},
};

impl Validator {
    pub(super) fn process_expression_ty(&mut self, exp: &mut Expression) -> anyhow::Result<()> {
        if exp.ret_ty.is_some() {
            return Ok(());
        }
        use crate::ast::expressions::ExpressionKind as EK;
        let ret_ty = match &mut *exp.kind {
            EK::Literal(lit) => {
                use crate::ast::expressions::literal::LiteralInfo as LI;
                match lit.info {
                    // The parser currently represents all numeric tokens as
                    // `Integer`; preserve the type of decimal literals here
                    // so the IR does not contain a float value with an i32
                    // type (for example, `0.` in a struct initializer).
                    LI::Integer { .. } if lit.data.contains('.') => TypeID::float(),
                    LI::Integer { .. } => TypeID::int(),
                    LI::String => TypeID::pointer(TypeID::uint_p(8)),
                    LI::Float { .. } => TypeID::float(),
                    LI::NullPointer => TypeID::pointer(TypeID::void()),
                }
            }
            EK::Identifier(id) => {
                let resolved = self.resolve_symbol_name(id)?;
                let ty = self.scope.get_symbol_ty(&resolved)?;
                *id = resolved;
                ty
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
                if let TypeID {
                    kind: TypeIDKind::Function(f),
                } = called.ret_ty.clone().unwrap()
                {
                    *f.ret_ty.clone()
                } else {
                    unreachable!()
                }
            }
            EK::Associated(owner, member) => {
                self.resolve_type_id(owner)?;
                let method_name = member
                    .last()
                    .ok_or_else(|| anyhow::anyhow!("associated expression has no member name"))?;
                let ty = self.ty_registry.type_data(owner);
                ty.methods
                    .get(&method_name.ident)
                    .map(|function| TypeID {
                        kind: TypeIDKind::Function(function.clone()),
                    })
                    .ok_or_else(|| {
                        anyhow::anyhow!(
                            "associated method `{}` is not defined for `{}`",
                            member,
                            owner
                        )
                    })?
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
            EK::If(conditional) => {
                self.process_expression(&mut conditional.condition)?;
                self.process_expression(&mut conditional.then)?;
                if let Some(else_) = &mut conditional.else_ {
                    self.process_expression(else_)?;
                    assert!(conditional.then.ret_ty == else_.ret_ty);
                }

                conditional.condition.ret_ty.clone().unwrap()
            }
            EK::UnaryOperation(oper) => {
                unreachable!("unary operator: {oper:?} should have been desugared")
            }
            EK::BinaryOperation(oper) => {
                unreachable!("binary operator: {oper:?} should have been desugared")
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
            // TODO: validate that the type passed is a primitive or a pointer!
            // also array for indexing, maybe, who knows
            EK::Intrinsic(intrinsic) => {
                for param in &mut intrinsic.parameters {
                    self.process_expression(param)?;
                }

                match &mut intrinsic.kind {
                    IntrinsicKind::Copy => intrinsic.parameters[0].clone().ret_ty.unwrap(),

                    IntrinsicKind::Eq { .. }
                    | IntrinsicKind::NEq { .. }
                    | IntrinsicKind::LEq { .. }
                    | IntrinsicKind::GEq { .. }
                    | IntrinsicKind::Les { .. }
                    | IntrinsicKind::Gre { .. } => TypeID::bool(),

                    IntrinsicKind::Neg
                    | IntrinsicKind::Add
                    | IntrinsicKind::Sub
                    | IntrinsicKind::Mul
                    | IntrinsicKind::Div
                    | IntrinsicKind::Mod => intrinsic.parameters[0].clone().ret_ty.unwrap(),

                    IntrinsicKind::IndexPtr => {
                        if let TypeIDKind::Pointer(p) =
                            intrinsic.parameters[0].clone().ret_ty.unwrap().kind
                        {
                            // `index_ptr` computes an address, so its result is a
                            // reference to the pointee rather than the pointee
                            // value itself.  Keeping the reference here is
                            // important for lowering: the surrounding trait
                            // method returns `&T`, and LLVM must therefore emit
                            // `ret ptr`, not load and return an `i32`.
                            TypeID::reference(*p)
                        } else if let TypeIDKind::MutablePointer(p) =
                            intrinsic.parameters[0].clone().ret_ty.unwrap().kind
                        {
                            TypeID::reference(*p)
                        } else {
                            unreachable!()
                        }
                    }

                    IntrinsicKind::Deref => {
                        match intrinsic.parameters[0].clone().ret_ty.unwrap().kind {
                            // separeted because when I track mutable status they behave differently
                            TypeIDKind::Pointer(p) | TypeIDKind::Reference(p) => *p,
                            TypeIDKind::MutablePointer(p) | TypeIDKind::MutableReference(p) => *p,
                            _ => unreachable!(),
                        }
                    }
                    IntrinsicKind::PrimitiveCoersion(ty_id) => ty_id.clone(),
                    td => todo!("{td:?}"),
                }
            }
            EK::While(while_) => {
                unreachable!("")
            }
            EK::TraitCall(call) => {
                for exp in &mut call.params {
                    self.process_expression(exp)?;
                }
                self.ty_registry.determine_type_of_trait_call(call);
                *self
                    .ty_registry
                    .type_data(&call.self_)
                    .trait_data(&call.trait_name)
                    .unwrap()
                    .methods
                    .get(&call.method)
                    .unwrap()
                    .ty
                    .ret_ty
                    .clone()
            }

            EK::MemberAccess(access) => {
                self.process_expression(&mut access.object)?;
                let ty = access.object.ret_ty.clone().unwrap();
                let ty_data = self.ty_registry.type_data(&ty);
                match &ty_data.shape.kind {
                    TypeKind::Struct(f) => {
                        let mut t = TypeID::void();
                        let mut found = false;
                        for (name, ty) in &f.members {
                            if *name == access.member.ident {
                                t = ty.clone();
                                found = true
                            }
                        }

                        if !found {
                            panic!();
                        }
                        t
                    }
                    td => todo!("{:?}\n{td:?}", access.object),
                }
            }
            td => todo!("{td}"),
        };

        exp.ret_ty = Some(ret_ty);
        return Ok(());
    }
}
