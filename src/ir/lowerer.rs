//! Minimal lowering from Niebo's slot IR to LLVM IR.
use super::{
    CallTarget, Function, Instruction, Intrinsic, Place, SlotID, StringID, Terminator, TypeID,
    Value, ValueKind,
};
use crate::{
    general::types::{
        IntegerPrecision,
        typeid::{PrimitiveTypeID, TypeIDKind},
        typeshape::{PrimitiveTypeShape, TypeKind},
    },
    validation::ty_registry::TypeRegistry,
};
use anyhow::{Context as _, Result};
use inkwell::{
    AddressSpace, FloatPredicate, IntPredicate,
    context::Context,
    module::Module,
    types::{ArrayType, BasicMetadataTypeEnum, BasicType, BasicTypeEnum},
    values::{BasicMetadataValueEnum, BasicValueEnum, FunctionValue, PointerValue},
};
use std::{collections::HashMap, num::NonZeroU32};

pub struct Lowerer<'ctx> {
    pub context: &'ctx Context,
    pub type_registry: &'ctx TypeRegistry,
}
impl<'ctx> Lowerer<'ctx> {
    pub fn new(context: &'ctx Context, type_registry: &'ctx TypeRegistry) -> Self {
        Self {
            context,
            type_registry,
        }
    }
    pub fn lower_module(&self, input: &super::Module) -> Result<Module<'ctx>> {
        let module = self.context.create_module("niebo");
        let strings = input
            .strings
            .iter()
            .enumerate()
            .map(|(id, bytes)| {
                let array = self.context.i8_type().array_type((bytes.len() + 1) as u32);
                let global = module.add_global(array, None, &format!("str.{id}"));
                global.set_linkage(inkwell::module::Linkage::Private);
                global.set_constant(true);
                global.set_initializer(&self.context.const_string(bytes, true));
                (StringID(id), (global.as_pointer_value(), array))
            })
            .collect::<HashMap<_, _>>();
        let mut funcs = HashMap::new();
        for d in &input.declarations {
            let n = d.name.to_string();
            funcs.insert(
                n.clone(),
                module.add_function(&n, self.function_type(d)?, None),
            );
        }

        for ir in &input.functions {
            let n = ir.decl.name.to_string();
            if !funcs.contains_key(&n) {
                let f = module.add_function(&n, self.function_type(&ir.decl)?, None);
                funcs.insert(n, f);
            }
        }

        for ir in &input.functions {
            let n = ir.decl.name.to_string();
            let f = *funcs
                .get(&n)
                .with_context(|| format!("missing function `{n}`"))?;
            self.lower_function(f, ir, &funcs, &strings)?;
        }

        Ok(module)
    }

    pub fn function_type(
        &self,
        d: &super::FunctionDeclaration,
    ) -> Result<inkwell::types::FunctionType<'ctx>> {
        let p = d
            .params
            .iter()
            .map(|t| self.llvm_type(t).map(Into::into))
            .collect::<Result<Vec<BasicMetadataTypeEnum>>>()?;
        if matches!(
            d.return_type.kind,
            TypeIDKind::Primitive(PrimitiveTypeID::Void)
        ) {
            Ok(self.context.void_type().fn_type(&p, d.variadic))
        } else {
            Ok(self.llvm_type(&d.return_type)?.fn_type(&p, d.variadic))
        }
    }

    fn llvm_type(&self, t: &TypeID) -> Result<BasicTypeEnum<'ctx>> {
        if matches!(t.kind, TypeIDKind::Named(_)) {
            return self.llvm_shape(&self.type_registry.type_data(t).shape);
        }
        // god I hate llvm
        Ok(match &t.kind {
            TypeIDKind::Primitive(PrimitiveTypeID::Bool) => self.context.bool_type().into(),
            TypeIDKind::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Bit(n)))
            | TypeIDKind::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Bit(n))) => self
                .context
                .custom_width_int_type(NonZeroU32::new(*n as u32).context("zero integer width")?)
                .map_err(|e| anyhow::anyhow!(e))?
                .into(),
            TypeIDKind::Primitive(PrimitiveTypeID::Int(IntegerPrecision::Size))
            | TypeIDKind::Primitive(PrimitiveTypeID::Uint(IntegerPrecision::Size)) => {
                self.context.i64_type().into()
            }
            TypeIDKind::Primitive(PrimitiveTypeID::Float(32)) => self.context.f32_type().into(),
            TypeIDKind::Primitive(PrimitiveTypeID::Float(_)) => self.context.f64_type().into(),
            TypeIDKind::Pointer(_)
            | TypeIDKind::MutablePointer(_)
            | TypeIDKind::Reference(_)
            | TypeIDKind::MutableReference(_) => {
                self.context.ptr_type(AddressSpace::default()).into()
            }
            TypeIDKind::Array(i) => self.llvm_type(i)?.array_type(1).into(),
            TypeIDKind::Struct(s) => self
                .context
                .struct_type(
                    &s.members
                        .iter()
                        .map(|(_, t)| self.llvm_type(t))
                        .collect::<Result<Vec<_>>>()?,
                    false,
                )
                .into(),
            _ => self.context.i8_type().into(),
        })
    }

    fn llvm_shape(
        &self,
        shape: &crate::general::types::typeshape::TypeShape,
    ) -> Result<BasicTypeEnum<'ctx>> {
        Ok(match &shape.kind {
            TypeKind::Primitive(PrimitiveTypeShape::Bool) => self.context.bool_type().into(),
            TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Bit(n)))
            | TypeKind::Primitive(PrimitiveTypeShape::Uint(IntegerPrecision::Bit(n))) => self
                .context
                .custom_width_int_type(NonZeroU32::new(*n as u32).context("zero integer width")?)
                .map_err(|e| anyhow::anyhow!(e))?
                .into(),
            TypeKind::Primitive(PrimitiveTypeShape::Int(IntegerPrecision::Size))
            | TypeKind::Primitive(PrimitiveTypeShape::Uint(IntegerPrecision::Size)) => {
                self.context.i64_type().into()
            }
            TypeKind::Primitive(PrimitiveTypeShape::Float(32)) => self.context.f32_type().into(),
            TypeKind::Primitive(PrimitiveTypeShape::Float(_)) => self.context.f64_type().into(),
            TypeKind::Primitive(PrimitiveTypeShape::Void) => self.context.i8_type().into(),
            TypeKind::Struct(structure) => self
                .context
                .struct_type(
                    &structure
                        .members
                        .iter()
                        .map(|(_, t)| self.llvm_type(t))
                        .collect::<Result<Vec<_>>>()?,
                    false,
                )
                .into(),
            TypeKind::Alias(t) => self.llvm_type(t)?,
            TypeKind::Pointer(_)
            | TypeKind::MutablePointer(_)
            | TypeKind::Reference(_)
            | TypeKind::MutableReference(_) => {
                self.context.ptr_type(AddressSpace::default()).into()
            }
            _ => self.context.i8_type().into(),
        })
    }

    fn lower_function(
        &self,
        f: FunctionValue<'ctx>,
        ir: &Function,
        funcs: &HashMap<String, FunctionValue<'ctx>>,
        strings: &HashMap<StringID, (PointerValue<'ctx>, ArrayType<'ctx>)>,
    ) -> Result<()> {
        if f.get_first_basic_block().is_some() {
            return Ok(());
        }
        let bs = ir
            .blocks
            .iter()
            .map(|b| {
                self.context
                    .append_basic_block(f, b.name.as_deref().unwrap_or("block"))
            })
            .collect::<Vec<_>>();
        let b = self.context.create_builder();
        let mut slots = HashMap::new();
        b.position_at_end(bs[ir.entry.0]);
        for s in &ir.slots {
            let t = self
                .llvm_type(&s.ty)
                .unwrap_or_else(|_| self.context.i8_type().into());
            slots.insert(
                s.id,
                (
                    b.build_alloca(t, s.name.as_deref().unwrap_or("slot"))?,
                    s.ty.clone(),
                ),
            );
        }
        for (i, id) in ir.params.iter().enumerate() {
            if let Some(v) = f.get_nth_param(i as u32) {
                b.build_store(slots[id].0, v)?;
            }
        }
        for (i, bb) in ir.blocks.iter().enumerate() {
            b.position_at_end(bs[i]);
            for x in &bb.instructions {
                self.instruction(&b, x, &slots, funcs, strings)?;
            }
            self.terminator(
                &b,
                &bb.terminator,
                &bs,
                &slots,
                &ir.decl.return_type,
                funcs,
                strings,
            )?;
            if bs[i].get_terminator().is_none() {
                b.build_unreachable()?;
            }
        }
        Ok(())
    }

    fn instruction(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        i: &Instruction,
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
        f: &HashMap<String, FunctionValue<'ctx>>,
        strings: &HashMap<StringID, (PointerValue<'ctx>, ArrayType<'ctx>)>,
    ) -> Result<()> {
        match i {
            Instruction::Store { destination, value } => {
                b.build_store(
                    self.place(b, destination, s)?,
                    self.value(b, value, s, f, strings)?,
                )?;
            }
            Instruction::Assign {
                destination,
                ty,
                operation,
            } => {
                b.build_store(
                    s[destination].0,
                    self.operation(b, ty, operation, s, f, strings)?,
                )?;
            }
        }
        Ok(())
    }

    fn operation(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        ty: &TypeID,
        o: &ValueKind,
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
        f: &HashMap<String, FunctionValue<'ctx>>,
        strings: &HashMap<StringID, (PointerValue<'ctx>, ArrayType<'ctx>)>,
    ) -> Result<BasicValueEnum<'ctx>> {
        match o {
            ValueKind::Load(p) => {
                Ok(b.build_load(self.llvm_type(ty)?, self.place(b, p, s)?, "load")?)
            }
            ValueKind::AddressOf(p) => Ok(self.place(b, p, s)?.into()),
            ValueKind::Cast { value, target } => {
                self.cast(b, self.value(b, value, s, f, strings)?, target)
            }
            ValueKind::Aggregate { members, .. } => {
                let lt = self.llvm_type(ty)?;
                if !matches!(lt, BasicTypeEnum::StructType(_)) {
                    todo!()
                }
                let st = lt.into_struct_type();
                let mut v = st.get_undef();
                for (n, m) in members.iter().enumerate() {
                    v = b
                        .build_insert_value(
                            v,
                            self.value(b, m, s, f, strings)?,
                            n as u32,
                            "member",
                        )?
                        .into_struct_value();
                }
                Ok(v.into())
            }
            ValueKind::FieldAddress { base, field } => {
                let base_ty = self.place_type(base, s)?;
                let structure = match self.llvm_type(&base_ty)? {
                    BasicTypeEnum::StructType(structure) => structure,
                    _ => anyhow::bail!("field address base is not a struct: {base_ty:?}"),
                };
                Ok(b.build_struct_gep(
                    structure,
                    self.place(b, base, s)?,
                    *field as u32,
                    "field.address",
                )?
                .into())
            }
            ValueKind::IndexAddress { base, index } => {
                let ptr = self.place(b, base, s)?;
                let index = self.value(b, index, s, f, strings)?.into_int_value();
                let element = match &ty.kind {
                    TypeIDKind::Pointer(i)
                    | TypeIDKind::MutablePointer(i)
                    | TypeIDKind::Reference(i)
                    | TypeIDKind::MutableReference(i) => self.llvm_type(i)?,
                    _ => anyhow::bail!("index address does not produce a pointer: {ty}"),
                };
                Ok(unsafe { b.build_gep(element, ptr, &[index], "index.address")? }.into())
            }
            ValueKind::Call { target, arguments } => {
                let vals = arguments
                    .iter()
                    .map(|v| self.value(b, v, s, f, strings))
                    .collect::<Result<Vec<_>>>()?;
                if let CallTarget::Intrinsic(x) = target {
                    return self.intrinsic(b, x, &vals, ty);
                }
                let c = match target {
                    CallTarget::Direct(n) => *f
                        .get(&n.to_string())
                        .with_context(|| format!("missing function `{n}`"))?,
                    _ => unreachable!(),
                };
                //  variadic arguments must be promoted lol
                //  for some fuckass reason
                let fixed_args = c.get_type().get_param_types().len();
                let args = vals
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        if c.get_type().is_var_arg()
                            && index >= fixed_args
                            && let BasicValueEnum::FloatValue(float) = value
                            && float.get_type() == self.context.f32_type()
                        {
                            let promoted = b.build_float_ext(
                                *float,
                                self.context.f64_type(),
                                "vararg.promote",
                            )?;
                            return Ok::<BasicMetadataValueEnum, anyhow::Error>(promoted.into());
                        }
                        Ok::<BasicMetadataValueEnum, anyhow::Error>((*value).into())
                    })
                    .collect::<Result<Vec<BasicMetadataValueEnum>>>()?;
                Ok(b.build_call(c, &args, "call")?
                    .try_as_basic_value()
                    .basic()
                    .unwrap())
            }
        }
    }

    fn intrinsic(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        i: &Intrinsic,
        a: &[BasicValueEnum<'ctx>],
        ty: &TypeID,
    ) -> Result<BasicValueEnum<'ctx>> {
        let x = a.first().copied().context("intrinsic has no operands")?;
        let y = a.get(1).copied();
        match i {
            Intrinsic::PrimitiveCoercion(target) => return self.primitive_coercion(b, x, target),
            Intrinsic::PointerCast(_) | Intrinsic::Copy => return Ok(x),
            Intrinsic::IndexPointer => {
                let ptr = a
                    .first()
                    .context("index.ptr has no pointer operand")?
                    .into_pointer_value();
                let idx = a
                    .get(1)
                    .context("index.ptr has no index operand")?
                    .into_int_value();
                let element = match &ty.kind {
                    TypeIDKind::Pointer(i)
                    | TypeIDKind::MutablePointer(i)
                    | TypeIDKind::Reference(i)
                    | TypeIDKind::MutableReference(i) => self.llvm_type(i)?,
                    _ => anyhow::bail!("index.ptr does not produce a pointer: {ty}"),
                };
                return Ok(unsafe { b.build_gep(element, ptr, &[idx], "index.ptr")? }.into());
            }
            _ => {}
        }

        if let BasicValueEnum::FloatValue(xf) = x {
            if matches!(i, Intrinsic::Negate) {
                return Ok(b.build_float_neg(xf, "neg")?.into());
            }
            let yf = y.context("missing operand")?.into_float_value();
            return Ok(match i {
                Intrinsic::Add => b.build_float_add(xf, yf, "add")?.into(),
                Intrinsic::Subtract => b.build_float_sub(xf, yf, "sub")?.into(),
                Intrinsic::Multiply => b.build_float_mul(xf, yf, "mul")?.into(),
                Intrinsic::Divide => b.build_float_div(xf, yf, "div")?.into(),
                Intrinsic::Equal => b
                    .build_float_compare(FloatPredicate::OEQ, xf, yf, "eq")?
                    .into(),
                Intrinsic::LessThan => b
                    .build_float_compare(FloatPredicate::OLT, xf, yf, "lt")?
                    .into(),
                Intrinsic::GreaterThan => b
                    .build_float_compare(FloatPredicate::OGT, xf, yf, "gt")?
                    .into(),
                Intrinsic::Copy => x,
                Intrinsic::NotEqual => b
                    .build_float_compare(FloatPredicate::ONE, xf, yf, "ne")?
                    .into(),
                Intrinsic::LessThanOrEqual => b
                    .build_float_compare(FloatPredicate::ULE, xf, yf, "lq")?
                    .into(),
                Intrinsic::GreaterThanOrEqual => b
                    .build_float_compare(FloatPredicate::UGE, xf, yf, "gq")?
                    .into(),
                td => todo!("{td:?}"),
            });
        }

        if let BasicValueEnum::IntValue(xi) = x {
            let yi = || y.context("missing operand").map(|v| v.into_int_value());
            return Ok(match i {
                Intrinsic::Add => b.build_int_add(xi, yi()?, "add")?.into(),
                Intrinsic::Subtract => b.build_int_sub(xi, yi()?, "sub")?.into(),
                Intrinsic::Multiply => b.build_int_mul(xi, yi()?, "mul")?.into(),
                Intrinsic::Divide => b.build_int_signed_div(xi, yi()?, "div")?.into(),
                Intrinsic::Remainder => b.build_int_signed_rem(xi, yi()?, "rem")?.into(),
                Intrinsic::Equal => b
                    .build_int_compare(IntPredicate::EQ, xi, yi()?, "eq")?
                    .into(),
                Intrinsic::NotEqual => b
                    .build_int_compare(IntPredicate::NE, xi, yi()?, "ne")?
                    .into(),
                Intrinsic::LessThan => b
                    .build_int_compare(IntPredicate::SLT, xi, yi()?, "lt")?
                    .into(),
                Intrinsic::LessThanOrEqual => b
                    .build_int_compare(IntPredicate::SLE, xi, yi()?, "le")?
                    .into(),
                Intrinsic::GreaterThan => b
                    .build_int_compare(IntPredicate::SGT, xi, yi()?, "gt")?
                    .into(),
                Intrinsic::GreaterThanOrEqual => b
                    .build_int_compare(IntPredicate::SGE, xi, yi()?, "ge")?
                    .into(),
                Intrinsic::Negate => b.build_int_neg(xi, "neg")?.into(),
                Intrinsic::Copy => x,
                td => todo!("{td:?}"),
            });
        }

        if let BasicValueEnum::PointerValue(xp) = x {
            let yp = || y.context("missing operand").map(|v| v.into_pointer_value());
            return Ok(match i {
                Intrinsic::Equal => b
                    .build_int_compare(IntPredicate::EQ, xp, yp()?, "eq")?
                    .into(),
                Intrinsic::NotEqual => b
                    .build_int_compare(IntPredicate::NE, xp, yp()?, "ne")?
                    .into(),
                Intrinsic::LessThan => b
                    .build_int_compare(IntPredicate::SLT, xp, yp()?, "lt")?
                    .into(),
                Intrinsic::LessThanOrEqual => b
                    .build_int_compare(IntPredicate::SLE, xp, yp()?, "le")?
                    .into(),
                Intrinsic::GreaterThan => b
                    .build_int_compare(IntPredicate::SGT, xp, yp()?, "gt")?
                    .into(),
                Intrinsic::GreaterThanOrEqual => b
                    .build_int_compare(IntPredicate::SGE, xp, yp()?, "ge")?
                    .into(),
                Intrinsic::Negate => b.build_int_neg(xp, "neg")?.into(),
                Intrinsic::Copy => x,
                td => todo!("{td:?}"),
            });
        }

        todo!("{i} {x:?}")
    }

    fn primitive_coercion(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        value: BasicValueEnum<'ctx>,
        target: &TypeID,
    ) -> Result<BasicValueEnum<'ctx>> {
        let target_type = self.llvm_type(target)?;
        Ok(match (value, target_type) {
            (BasicValueEnum::IntValue(value), BasicTypeEnum::IntType(target)) => {
                b.build_int_cast(value, target, "coerce")?.into()
            }
            (BasicValueEnum::IntValue(value), BasicTypeEnum::FloatType(target)) => {
                b.build_signed_int_to_float(value, target, "coerce")?.into()
            }
            (BasicValueEnum::FloatValue(value), BasicTypeEnum::IntType(target)) => {
                b.build_float_to_signed_int(value, target, "coerce")?.into()
            }
            (BasicValueEnum::FloatValue(value), BasicTypeEnum::FloatType(target)) => {
                b.build_float_cast(value, target, "coerce")?.into()
            }
            (BasicValueEnum::PointerValue(value), BasicTypeEnum::PointerType(_)) => value.into(),
            (_, _) => anyhow::bail!("unsupported primitive coercion to {target_type:?}"),
        })
    }

    fn cast(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        v: BasicValueEnum<'ctx>,
        t: &TypeID,
    ) -> Result<BasicValueEnum<'ctx>> {
        let x = self.llvm_type(t)?;
        Ok(match (v, x) {
            // Niebo references and raw pointers are both represented as LLVM
            // `ptr`.  A cast between them changes only the source-level type;
            // it must not turn the address into a null pointer.
            (BasicValueEnum::PointerValue(a), BasicTypeEnum::PointerType(_)) => a.into(),
            (BasicValueEnum::IntValue(a), BasicTypeEnum::IntType(bt)) => {
                b.build_int_cast(a, bt, "cast")?.into()
            }
            (BasicValueEnum::FloatValue(a), BasicTypeEnum::FloatType(bt)) => {
                b.build_float_cast(a, bt, "cast")?.into()
            }
            (_, _) => todo!(),
        })
    }

    fn value(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        v: &Value,
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
        f: &HashMap<String, FunctionValue<'ctx>>,
        strings: &HashMap<StringID, (PointerValue<'ctx>, ArrayType<'ctx>)>,
    ) -> Result<BasicValueEnum<'ctx>> {
        return Ok(match v {
            Value::Slot(i) => b.build_load(self.llvm_type(&s[i].1)?, s[i].0, "value")?,
            Value::Integer { value, ty, .. } => self
                .llvm_type(ty)?
                .into_int_type()
                .const_int(*value as u64, false)
                .into(),
            Value::Float { value, ty } => {
                println!("{value} {ty}");
                self.llvm_type(ty)?
                    .into_float_type()
                    .const_float(*value)
                    .into()
            }
            Value::Bool(x) => self.context.bool_type().const_int(*x as u64, false).into(),
            Value::Null(_) => self
                .context
                .ptr_type(AddressSpace::default())
                .const_null()
                .into(),
            Value::String(id) => {
                let (global, array) = strings.get(id).context("missing string constant")?;
                let zero = self.context.i32_type().const_zero();
                unsafe { b.build_in_bounds_gep(*array, *global, &[zero, zero], "str")? }.into()
            }
            Value::Function(n) => f
                .get(&n.to_string())
                .with_context(|| format!("missing function `{n}`"))?
                .as_global_value()
                .as_pointer_value()
                .into(),
        });
    }

    fn place(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        p: &Place,
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
    ) -> Result<PointerValue<'ctx>> {
        match p {
            Place::Slot(i) => Ok(s[i].0),
            Place::Address(i) => Ok(b
                .build_load(
                    self.context.ptr_type(AddressSpace::default()),
                    s[i].0,
                    "address",
                )?
                .into_pointer_value()),
        }
    }

    fn place_type(
        &self,
        p: &Place,
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
    ) -> Result<TypeID> {
        match p {
            Place::Slot(i) => Ok(s[i].1.clone()),
            Place::Address(i) => match &s[i].1.kind {
                TypeIDKind::Pointer(t)
                | TypeIDKind::MutablePointer(t)
                | TypeIDKind::Reference(t)
                | TypeIDKind::MutableReference(t) => Ok((**t).clone()),
                other => anyhow::bail!("address place has non-pointer type: {other:?}"),
            },
        }
    }

    fn terminator(
        &self,
        b: &inkwell::builder::Builder<'ctx>,
        t: &Terminator,
        bs: &[inkwell::basic_block::BasicBlock<'ctx>],
        s: &HashMap<SlotID, (PointerValue<'ctx>, TypeID)>,
        ret: &TypeID,
        f: &HashMap<String, FunctionValue<'ctx>>,
        strings: &HashMap<StringID, (PointerValue<'ctx>, ArrayType<'ctx>)>,
    ) -> Result<()> {
        match t {
            Terminator::Jump(x) => {
                b.build_unconditional_branch(bs[x.0])?;
            }
            Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => {
                let c = self.value(b, condition, s, f, strings)?.into_int_value();
                b.build_conditional_branch(c, bs[then_block.0], bs[else_block.0])?;
            }
            Terminator::Return(v) => {
                if let Some(v) = v {
                    let x = self.value(b, v, s, f, strings)?;
                    b.build_return(Some(&x))?;
                } else if matches!(ret.kind, TypeIDKind::Primitive(PrimitiveTypeID::Void)) {
                    b.build_return(None)?;
                }
            }
            Terminator::Unreachable => {
                b.build_unreachable()?;
            }
        }
        Ok(())
    }
}
