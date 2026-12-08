use std::fmt::{self, Display, Formatter, Write};

use crate::general::source_formatter::SourceFormatter;

use super::*;

fn indent(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    write!(f, "{:width$}", "", width = depth * 4)
}

fn symbol(name: &QualifiedName) -> String {
    format!("@{name}")
}

fn slot(id: SlotID) -> String {
    format!("%{id}")
}

fn block(id: BlockID) -> String {
    format!("bb{id}")
}

fn write_signature(
    f: &mut Formatter<'_>,
    declaration: &FunctionDeclaration,
    params: Option<&[SlotID]>,
) -> fmt::Result {
    write!(
        f,
        "{} {}(",
        declaration.return_type,
        symbol(&declaration.name)
    )?;
    for (index, ty) in declaration.params.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        write!(f, "{ty}")?;
        if let Some(id) = params.and_then(|params| params.get(index)) {
            write!(f, " {}", slot(*id))?;
        }
    }
    if declaration.variadic {
        if !declaration.params.is_empty() {
            write!(f, ", ")?;
        }
        write!(f, "...")?;
    }
    write!(f, ")")
}

impl SourceFormatter for Module {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        let mut first = true;
        for (id, bytes) in self.strings.iter().enumerate() {
            if !first {
                writeln!(f)?;
            }
            indent(f, depth)?;
            write!(
                f,
                "@str.{id} = private constant [{} x i8] c\"{}\"",
                bytes.len(),
                EscapedBytes(bytes)
            )?;
            first = false;
        }
        for declaration in &self.declarations {
            if !first {
                writeln!(f)?;
            }
            declaration.fmt_source(f, depth)?;
            first = false;
        }
        for function in &self.functions {
            if !first {
                writeln!(f)?;
            }
            function.fmt_source(f, depth)?;
            first = false;
        }
        Ok(())
    }
}

struct EscapedBytes<'a>(&'a [u8]);

impl Display for EscapedBytes<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            match byte {
                b' '..=b'~' if !matches!(byte, b'"' | b'\\') => f.write_char(*byte as char)?,
                _ => write!(f, "\\{byte:02X}")?,
            }
        }
        Ok(())
    }
}

impl SourceFormatter for FunctionDeclaration {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        write!(f, "declare ")?;
        write_signature(f, self, None)
    }
}

impl SourceFormatter for Function {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        write!(f, "define ")?;
        write_signature(f, &self.decl, Some(&self.params))?;
        writeln!(f, " {{")?;

        for variable in &self.variables {
            indent(f, depth + 1)?;
            writeln!(
                f,
                "; variable {} -> {} ({}, {}, declared in %{})",
                variable.name,
                slot(variable.slot),
                if variable.parameter {
                    "parameter"
                } else {
                    "local"
                },
                if variable.mutable {
                    "mutable"
                } else {
                    "immutable"
                },
                block(variable.declared_in),
            )?;
        }
        if !self.variables.is_empty() {
            writeln!(f)?;
        }

        for local in self
            .slots
            .iter()
            .filter(|slot| !self.params.contains(&slot.id))
        {
            indent(f, depth + 1)?;
            write!(f, "{} = alloca {}", slot(local.id), local.ty)?;
            if let Some(name) = &local.name {
                write!(f, " ; {name}")?;
            }
            writeln!(f)?;
        }
        if self
            .slots
            .iter()
            .any(|slot| !self.params.contains(&slot.id))
            && !self.blocks.is_empty()
        {
            writeln!(f)?;
        }

        indent(f, depth + 1)?;
        writeln!(f, "; entry: %{}", block(self.entry))?;

        for (index, basic_block) in self.blocks.iter().enumerate() {
            basic_block.fmt_source(f, depth + 1)?;
            if index + 1 != self.blocks.len() {
                writeln!(f)?;
            }
        }
        indent(f, depth)?;
        write!(f, "}}")
    }
}

impl SourceFormatter for Slot {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        write!(f, "{} = alloca {}", slot(self.id), self.ty)?;
        if let Some(name) = &self.name {
            write!(f, " ; {name}")?;
        }
        Ok(())
    }
}

impl SourceFormatter for BasicBlock {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth.saturating_sub(1))?;
        write!(f, "{}:", block(self.id))?;
        if let Some(name) = &self.name {
            write!(f, " ; {name}")?;
        }
        writeln!(f)?;
        for instruction in &self.instructions {
            instruction.fmt_source(f, depth)?;
            writeln!(f)?;
        }
        self.terminator.fmt_source(f, depth)
    }
}

impl SourceFormatter for Instruction {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        match self {
            Instruction::Assign {
                destination,
                ty,
                operation,
            } => {
                write!(f, "{} = ", slot(*destination))?;
                operation.fmt_typed(f, ty)
            }
            Instruction::Store { destination, value } => {
                write!(f, "store {value}, {destination}")
            }
        }
    }
}

impl ValueKind {
    fn fmt_typed(&self, f: &mut Formatter<'_>, result_ty: &TypeID) -> fmt::Result {
        match self {
            Self::Load(place) => write!(f, "load {result_ty}, {place}"),
            Self::AddressOf(place) => write!(f, "addr {place}"),
            Self::Call { target, arguments } => {
                write!(f, "call {result_ty} {target}(")?;
                write_values(f, arguments)?;
                write!(f, ")")
            }
            Self::Cast { value, target } => write!(f, "cast {value} to {target}"),
            Self::FieldAddress { base, field } => {
                write!(f, "getfieldptr {base}, {field}")
            }
            Self::IndexAddress { base, index } => {
                write!(f, "getindexptr {base}, {index}")
            }
            Self::Aggregate { ty, members } => {
                write!(f, "aggregate {ty} {{ ")?;
                write_values(f, members)?;
                write!(f, " }}")
            }
        }
    }
}

impl SourceFormatter for ValueKind {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        self.fmt_typed(f, &TypeID::void())
    }
}

fn write_values(f: &mut Formatter<'_>, values: &[Value]) -> fmt::Result {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        write!(f, "{value}")?;
    }
    Ok(())
}

impl Display for Place {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Place::Slot(id) => write!(f, "{}", slot(*id)),
            Place::Address(id) => write!(f, "*{}", slot(*id)),
        }
    }
}

impl SourceFormatter for Place {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        Display::fmt(self, f)
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Value::Slot(id) => write!(f, "{}", slot(*id)),
            Value::Integer {
                positive,
                value,
                ty,
            } => {
                write!(f, "{ty} ")?;
                if !positive {
                    write!(f, "-")?;
                }
                write!(f, "{value}")
            }
            Value::Float { value, ty } => write!(f, "{ty} {value}"),
            Value::Bool(value) => write!(f, "bool {value}"),
            Value::Null(ty) => write!(f, "{ty} null"),
            Value::String(id) => write!(f, "@str.{id}"),
            Value::Function(name) => write!(f, "{}", symbol(name)),
        }
    }
}

impl SourceFormatter for Value {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        Display::fmt(self, f)
    }
}

impl Display for CallTarget {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            CallTarget::Direct(name) => write!(f, "{}", symbol(name)),
            CallTarget::Indirect(id) => write!(f, "{}", slot(*id)),
            CallTarget::Intrinsic(intrinsic) => write!(f, "llvm.{intrinsic}"),
        }
    }
}

impl SourceFormatter for CallTarget {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        Display::fmt(self, f)
    }
}

impl Display for Intrinsic {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Intrinsic::PrimitiveCoercion(ty) => write!(f, "coerce.{ty}"),
            Intrinsic::PointerCast(ty) => write!(f, "ptrcast.{ty}"),
            Intrinsic::Copy => write!(f, "copy"),
            Intrinsic::IndexPointer => write!(f, "index.ptr"),
            Intrinsic::Negate => write!(f, "neg"),
            Intrinsic::Add => write!(f, "add"),
            Intrinsic::Subtract => write!(f, "sub"),
            Intrinsic::Multiply => write!(f, "mul"),
            Intrinsic::Divide => write!(f, "div"),
            Intrinsic::Remainder => write!(f, "rem"),
            Intrinsic::Equal => write!(f, "eq"),
            Intrinsic::NotEqual => write!(f, "ne"),
            Intrinsic::LessThan => write!(f, "lt"),
            Intrinsic::LessThanOrEqual => write!(f, "le"),
            Intrinsic::GreaterThan => write!(f, "gt"),
            Intrinsic::GreaterThanOrEqual => write!(f, "ge"),
        }
    }
}

impl SourceFormatter for Intrinsic {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        Display::fmt(self, f)
    }
}

impl SourceFormatter for Terminator {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        match self {
            Terminator::Jump(target) => write!(f, "br label %{}", block(*target)),
            Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => write!(
                f,
                "br {condition}, label %{}, label %{}",
                block(*then_block),
                block(*else_block)
            ),
            Terminator::Return(Some(value)) => write!(f, "ret {value}"),
            Terminator::Return(None) => write!(f, "ret void"),
            Terminator::Unreachable => write!(f, "unreachable"),
        }
    }
}
