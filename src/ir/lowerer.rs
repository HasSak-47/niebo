//! Minimal lowering from Niebo's slot IR to LLVM IR.
use super::{
    CallTarget, Function, Instruction, Intrinsic, Place, SlotID, StringID, Terminator, TypeID,
    Value, ValueKind,
};
use crate::general::types::{
    IntegerPrecision,
    typeid::{PrimitiveTypeID, TypeIDKind},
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
}
impl<'ctx> Lowerer<'ctx> {
    pub fn new(context: &'ctx Context) -> Self {
        Self { context }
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
            let f = if let Some(f) = funcs.get(&n) {
                *f
            } else {
                let f = module.add_function(&n, self.function_type(&ir.decl)?, None);
                funcs.insert(n, f);
                f
            };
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
            self.terminator(&b, &bb.terminator, &bs, &slots, &ir.decl.return_type, funcs, strings)?;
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
                b.build_store(self.place(b, destination, s)?, self.value(b, value, s, f, strings)?)?;
            }
            Instruction::Assign {
                destination,
                ty,
                operation,
            } => {
                b.build_store(s[destination].0, self.operation(b, ty, operation, s, f, strings)?)?;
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
            ValueKind::Cast { value, target } => self.cast(b, self.value(b, value, s, f, strings)?, target),
            ValueKind::Aggregate { members, .. } => {
                let lt = self.llvm_type(ty)?;
                if !matches!(lt, BasicTypeEnum::StructType(_)) {
                    return Ok(self.zero(ty));
                }
                let st = lt.into_struct_type();
                let mut v = st.get_undef();
                for (n, m) in members.iter().enumerate() {
                    v = b
                        .build_insert_value(v, self.value(b, m, s, f, strings)?, n as u32, "member")?
                        .into_struct_value();
                }
                Ok(v.into())
            }
            ValueKind::FieldAddress { .. } | ValueKind::IndexAddress { .. } => {
                if let TypeIDKind::Pointer(i)
                | TypeIDKind::MutablePointer(i)
                | TypeIDKind::Reference(i)
                | TypeIDKind::MutableReference(i) = &ty.kind
                {
                    Ok(b.build_alloca(self.llvm_type(i)?, "address")?.into())
                } else {
                    Ok(self
                        .context
                        .ptr_type(AddressSpace::default())
                        .const_null()
                        .into())
                }
            }
            ValueKind::Call { target, arguments } => {
                let vals = arguments
                    .iter()
                    .map(|v| self.value(b, v, s, f, strings))
                    .collect::<Result<Vec<_>>>()?;
                if let CallTarget::Intrinsic(x) = target {
                    return self.intrinsic(b, x, &vals, ty);
                }
                let args = vals
                    .iter()
                    .map(|v| (*v).into())
                    .collect::<Vec<BasicMetadataValueEnum>>();
                let c = match target {
                    CallTarget::Direct(n) => match f.get(&n.to_string()) {
                        Some(c) => *c,
                        None => return Ok(self.zero(ty)),
                    },
                    _ => return Ok(self.zero(ty)),
                };
                Ok(b.build_call(c, &args, "call")?
                    .try_as_basic_value()
                    .basic()
                    .unwrap_or_else(|| self.zero(ty)))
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
        if matches!(i, Intrinsic::Copy) {
            return Ok(x);
        }
        if matches!(
            i,
            Intrinsic::PrimitiveCoercion(_) | Intrinsic::PointerCast(_) | Intrinsic::IndexPointer
        ) {
            return Ok(x);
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
                _ => self.zero(ty),
            });
        }
        if !matches!(x, BasicValueEnum::IntValue(_)) {
            return Ok(self.zero(ty));
        }
        let xi = x.into_int_value();
        let yi = || y.context("missing operand").map(|v| v.into_int_value());
        Ok(match i {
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
            _ => self.zero(ty),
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
            (_, _) => self.zero(t),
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
        Ok(match v {
            Value::Slot(i) => b.build_load(self.llvm_type(&s[i].1)?, s[i].0, "value")?,
            Value::Integer { value, ty, .. } => self
                .llvm_type(ty)?
                .into_int_type()
                .const_int(*value as u64, false)
                .into(),
            Value::Float { value, ty } => self
                .llvm_type(ty)?
                .into_float_type()
                .const_float(*value)
                .into(),
            Value::Bool(x) => self.context.bool_type().const_int(*x as u64, false).into(),
            Value::Null(_) => self.context.ptr_type(AddressSpace::default()).const_null().into(),
            Value::String(id) => {
                let (global, array) = strings.get(id).context("missing string constant")?;
                let zero = self.context.i32_type().const_zero();
                unsafe { b.build_in_bounds_gep(*array, *global, &[zero, zero], "str")? }.into()
            }
            Value::Function(n) => f
                .get(&n.to_string())
                .context("missing function")?
                .as_global_value()
                .as_pointer_value()
                .into(),
        })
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
                } else {
                    // A bare `return;` is accepted by the front-end (and is
                    // commonly used for an early exit from `main`).  It must
                    // still terminate the LLVM function; leaving the block
                    // unterminated causes the fallback `unreachable` to be
                    // emitted and can make control-flow appear to fall into a
                    // later block.  Use the type's zero value as its return.
                    let zero = self.zero(ret);
                    b.build_return(Some(&zero))?;
                }
            }
            Terminator::Unreachable => {
                b.build_unreachable()?;
            }
        }
        Ok(())
    }

    fn zero(&self, t: &TypeID) -> BasicValueEnum<'ctx> {
        self.llvm_type(t)
            .map(|x| x.const_zero())
            .unwrap_or_else(|_| self.context.i8_type().const_zero().into())
    }
}
