use std::fmt::{self, Display, Formatter};

use crate::{
    ast::{
        Definition, DefinitionKind, Implementation, Import, TraitImplementation, Variable,
        Visibility,
        expressions::{
            Expression, ExpressionKind, TraitCall, block::Block, intrinsic::IntrinsicKind,
        },
        function::{FunctionC, FunctionDeclaration},
        module::Module,
        statements::{Statement, StatementKind},
    },
    general::types::typeshape::{TypeKind, TypeShape},
};

pub trait SourceFormatter {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result;

    fn source(&self, depth: usize) -> Source<'_, Self>
    where
        Self: Sized,
    {
        Source { value: self, depth }
    }
}

pub struct Source<'a, T: ?Sized> {
    value: &'a T,
    depth: usize,
}

impl<T: SourceFormatter + ?Sized> Display for Source<'_, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.value.fmt_source(f, self.depth)
    }
}

fn indent(f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
    write!(f, "{:width$}", "", width = depth * 4)
}

fn local_name(definition: &Definition) -> impl Display + '_ {
    definition.name.last().expect("definitions have a name")
}

fn visibility(f: &mut Formatter<'_>, value: &Visibility) -> fmt::Result {
    match value {
        Visibility::Private => Ok(()),
        Visibility::Module => write!(f, "module "),
        Visibility::Public => write!(f, "pub "),
    }
}

impl SourceFormatter for Module {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        let mut first = true;
        for import in &self.imports {
            if !first {
                writeln!(f)?;
            }
            indent(f, depth)?;
            write!(f, "{};", import.source(depth))?;
            first = false;
        }
        for definition in &self.definitions {
            if !first {
                writeln!(f)?;
            }
            definition.fmt_source(f, depth)?;
            first = false;
        }
        for implementation in &self.impls {
            if !first {
                writeln!(f)?;
            }
            implementation.fmt_source(f, depth)?;
            first = false;
        }
        for implementation in &self.trait_impls {
            if !first {
                writeln!(f)?;
            }
            implementation.fmt_source(f, depth)?;
            first = false;
        }
        Ok(())
    }
}

impl SourceFormatter for Import {
    fn fmt_source(&self, f: &mut Formatter<'_>, _depth: usize) -> fmt::Result {
        Display::fmt(self, f)
    }
}

impl SourceFormatter for Definition {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        // Local variables are represented by `Definition` too, but visibility
        // modifiers are not valid on a `let` statement.
        if depth == 0
            || !matches!(
                self.kind,
                DefinitionKind::Variable(_) | DefinitionKind::VarC(_)
            )
        {
            visibility(f, &self.visibility)?;
        }
        let name = local_name(self);
        match &self.kind {
            DefinitionKind::Variable(variable) | DefinitionKind::VarC(variable) => {
                format_variable(f, name, variable, depth > 0)?;
                write!(f, ";")
            }
            DefinitionKind::Type(shape) => format_type_definition(f, name, shape),
            DefinitionKind::FunctionDeclaration(declaration) => {
                format_function_declaration(f, name, declaration)?;
                write!(f, ";")
            }
            DefinitionKind::FunctionDefinition(function) => {
                format_function_declaration(f, name, &function.decl)?;
                write!(f, " ")?;
                function.body.fmt_source(f, depth)
            }
            DefinitionKind::FunctionC(function) => {
                format_c_function(f, name, function)?;
                write!(f, ";")
            }
            DefinitionKind::Module(module) => {
                write!(f, "lib {name}")?;
                if matches!(module.kind, crate::ast::module::ModuleKind::ExFile) {
                    write!(f, ";")
                } else {
                    writeln!(f, " {{")?;
                    module.fmt_source(f, depth + 1)?;
                    if !module.imports.is_empty()
                        || !module.definitions.is_empty()
                        || !module.impls.is_empty()
                        || !module.trait_impls.is_empty()
                    {
                        writeln!(f)?;
                    }
                    indent(f, depth)?;
                    write!(f, "}}")
                }
            }
            DefinitionKind::Trait(trait_) => {
                writeln!(f, "inter {name}{} {{", trait_.template)?;
                let mut associated: Vec<_> = trait_.associated_types.iter().collect();
                associated.sort_by_key(|(name, _)| *name);
                for (name, declaration) in associated {
                    indent(f, depth + 1)?;
                    write!(f, "type {name}")?;
                    if let Some(default) = &declaration.default {
                        write!(f, " = {default}")?;
                    }
                    writeln!(f, ";")?;
                }
                let mut functions: Vec<_> = trait_.functions.iter().collect();
                functions.sort_by_key(|(name, _)| *name);
                for (name, declaration) in functions {
                    indent(f, depth + 1)?;
                    format_function_declaration(f, name, declaration)?;
                    writeln!(f, ";")?;
                }
                indent(f, depth)?;
                write!(f, "}}")
            }
            DefinitionKind::Implementation(value) => value.fmt_source_after_indent(f, depth),
            DefinitionKind::TraitImplementation(value) => value.fmt_source_after_indent(f, depth),
        }
    }
}

fn format_variable(
    f: &mut Formatter<'_>,
    name: impl Display,
    variable: &Variable,
    local: bool,
) -> fmt::Result {
    write!(f, "{}", if local { "let" } else { "const" })?;
    if variable.mutable {
        write!(f, " mut")?;
    }
    write!(f, " {name}")?;
    if let Some(ty) = &variable.ty {
        write!(f, ": {ty}")?;
    }
    write!(f, " = {}", variable.value.source(0))
}

fn format_type_definition(
    f: &mut Formatter<'_>,
    name: impl Display,
    shape: &TypeShape,
) -> fmt::Result {
    match &shape.kind {
        TypeKind::Struct(data) => format_members(f, "struct", name, &data.members),
        TypeKind::Union(data) => format_members(f, "union", name, &data.members),
        TypeKind::Variant(data) => format_members(f, "variant", name, &data.members),
        TypeKind::Alias(ty) => write!(f, "type {name} = {ty};"),
        _ => write!(f, "type {name} = {shape};"),
    }
}

fn format_members(
    f: &mut Formatter<'_>,
    kind: &str,
    name: impl Display,
    members: &[(String, crate::general::types::typeid::TypeID)],
) -> fmt::Result {
    write!(f, "{kind} {name} {{")?;
    for (index, (field, ty)) in members.iter().enumerate() {
        if index != 0 {
            write!(f, ",")?;
        }
        write!(f, " {field}: {ty}")?;
    }
    if !members.is_empty() {
        write!(f, ", ")?;
    }
    write!(f, "}}")
}

fn format_function_declaration(
    f: &mut Formatter<'_>,
    name: impl Display,
    declaration: &FunctionDeclaration,
) -> fmt::Result {
    format_attributes(f, &declaration.attributes)?;
    if declaration.constant {
        write!(f, "const ")?;
    }
    write!(f, "fn {name}{}(", declaration.template)?;
    for (index, (name, ty)) in declaration.parameters.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        write!(f, "{name}: {ty}")?;
    }
    if declaration.varidic {
        if !declaration.parameters.is_empty() {
            write!(f, ", ")?;
        }
        write!(f, "...")?;
    }
    write!(f, ")")?;
    if let Some(ty) = &declaration.return_ty {
        write!(f, " -> {ty}")?;
    }
    Ok(())
}

fn format_c_function(
    f: &mut Formatter<'_>,
    name: impl Display,
    function: &FunctionC,
) -> fmt::Result {
    format_attributes(f, &function.attributes)?;
    if function.constant {
        write!(f, "const ")?;
    }
    write!(f, "fn {name}(")?;
    for (index, (name, ty)) in function.parameters.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        if let Some(name) = name {
            write!(f, "{name}: ")?;
        }
        write!(f, "{ty}")?;
    }
    if function.varidic {
        if !function.parameters.is_empty() {
            write!(f, ", ")?;
        }
        write!(f, "...")?;
    }
    write!(f, ")")?;
    if let Some(ty) = &function.return_ty {
        write!(f, " -> {ty}")?;
    }
    Ok(())
}

fn format_attributes(f: &mut Formatter<'_>, attributes: &[crate::ast::Attribute]) -> fmt::Result {
    for attribute in attributes {
        write!(f, "@{}(", attribute.name)?;
        for (index, parameter) in attribute.parameters.iter().enumerate() {
            if index != 0 {
                write!(f, ", ")?;
            }
            write!(f, "{}", parameter.source(0))?;
        }
        write!(f, ") ")?;
    }
    Ok(())
}

impl Implementation {
    fn fmt_source_after_indent(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        writeln!(f, "methods {} {{", self.target)?;
        format_definition_body(f, &self.definitions, depth)
    }
}

impl SourceFormatter for Implementation {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        self.fmt_source_after_indent(f, depth)
    }
}

impl TraitImplementation {
    fn fmt_source_after_indent(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        writeln!(
            f,
            "extend{} {} as {} {{",
            self.templates, self.target, self.trait_path
        )?;
        format_definition_body(f, &self.definitions, depth)
    }
}

impl SourceFormatter for TraitImplementation {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        indent(f, depth)?;
        self.fmt_source_after_indent(f, depth)
    }
}

fn format_definition_body(
    f: &mut Formatter<'_>,
    definitions: &[Definition],
    depth: usize,
) -> fmt::Result {
    for definition in definitions {
        definition.fmt_source(f, depth + 1)?;
        writeln!(f)?;
    }
    indent(f, depth)?;
    write!(f, "}}")
}

impl SourceFormatter for Block {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        if self.statements.is_empty() {
            return write!(f, "{{}}");
        }
        writeln!(f, "{{")?;
        for statement in &self.statements {
            statement.fmt_source(f, depth + 1)?;
            writeln!(f)?;
        }
        indent(f, depth)?;
        write!(f, "}}")
    }
}

impl SourceFormatter for Statement {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        match &self.kind {
            StatementKind::Definition(value) => value.fmt_source(f, depth),
            _ => {
                indent(f, depth)?;
                match &self.kind {
                    StatementKind::Import(value) => write!(f, "{};", value.source(depth)),
                    StatementKind::Expression(value) => write!(f, "{};", value.source(depth)),
                    StatementKind::Break(label) => {
                        write!(f, "break")?;
                        if let Some(label) = label {
                            write!(f, " {label}")?;
                        }
                        write!(f, ";")
                    }
                    StatementKind::Continue => write!(f, "continue;"),
                    StatementKind::Use(path) => write!(f, "use {path};"),
                    StatementKind::Return(value) => {
                        write!(f, "return")?;
                        if let Some(value) = value {
                            write!(f, " {}", value.source(depth))?;
                        }
                        write!(f, ";")
                    }
                    StatementKind::Value(value) => {
                        write!(f, "value")?;
                        if let Some(value) = value {
                            write!(f, " {}", value.source(depth))?;
                        }
                        write!(f, ";")
                    }
                    StatementKind::Definition(_) => unreachable!(),
                }
            }
        }
    }
}

impl SourceFormatter for Expression {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        match self.kind.as_ref() {
            ExpressionKind::Block(value) => value.fmt_source(f, depth),
            ExpressionKind::If(value) => {
                write!(f, "if {} ", value.condition.source(depth))?;
                value.then.fmt_source(f, depth)?;
                if let Some(other) = &value.else_ {
                    write!(f, " else ")?;
                    other.fmt_source(f, depth)?;
                }
                Ok(())
            }
            ExpressionKind::Loop(value) => {
                if let Some(label) = &value.label {
                    write!(f, "{label}: ")?;
                }
                write!(f, "loop ")?;
                value.body.fmt_source(f, depth)
            }
            ExpressionKind::While(value) => {
                if let Some(label) = &value.label {
                    write!(f, "{label}: ")?;
                }
                write!(f, "while {} ", value.condition.source(depth))?;
                value.then.fmt_source(f, depth)
            }
            ExpressionKind::Call(value) => {
                write!(f, "{}(", value.called.source(depth))?;
                format_expressions(f, &value.parameters, depth)?;
                write!(f, ")")
            }
            ExpressionKind::MethodCall(value) => {
                write!(f, "{}.{}(", value.object.source(depth), value.method)?;
                format_expressions(f, &value.params, depth)?;
                write!(f, ")")
            }
            ExpressionKind::MemberAccess(value) => {
                write!(f, "{}.{}", value.object.source(depth), value.member)
            }
            ExpressionKind::StructInit(value) => {
                write!(f, "{} {{", value.id)?;
                for (index, (name, expression)) in value.params.iter().enumerate() {
                    if index != 0 {
                        write!(f, ",")?;
                    }
                    write!(f, " {name}: {}", expression.source(depth))?;
                }
                if !value.params.is_empty() {
                    write!(f, ", ")?;
                }
                write!(f, "}}")
            }
            ExpressionKind::Intrinsic(value) => {
                write!(f, "@{}(", intrinsic_name(&value.kind))?;
                format_expressions(f, &value.parameters, depth)?;
                write!(f, ")")
            }
            ExpressionKind::BinaryOperation(value)
                if matches!(
                    value.operator,
                    crate::ast::expressions::operations::BinaryOperator::Index
                ) =>
            {
                write!(
                    f,
                    "{}[{}]",
                    value.operands[0].source(depth),
                    value.operands[1].source(depth)
                )
            }
            ExpressionKind::BinaryOperation(value) => write!(
                f,
                "({} {} {})",
                value.operands[0].source(depth),
                value.operator,
                value.operands[1].source(depth)
            ),
            ExpressionKind::UnaryOperation(value) => {
                write!(f, "({}{})", value.operator, value.operand.source(depth))
            }
            ExpressionKind::Reference(value) => write!(
                f,
                "&{}{}",
                if value.mutable { "mut " } else { "" },
                value.operand.source(depth)
            ),
            ExpressionKind::Assignment(left, right) => {
                write!(f, "{} = {}", left.source(depth), right.source(depth))
            }
            ExpressionKind::Casting(value, ty) => write!(f, "{} as {ty}", value.source(depth)),
            ExpressionKind::Associated(ty, name) => write!(f, "{ty}::{name}"),
            ExpressionKind::TraitCall(call) => call.fmt_source(f, depth),
            ExpressionKind::Literal(value) => {
                if matches!(
                    value.info,
                    crate::ast::expressions::literal::LiteralInfo::NullPointer
                ) {
                    write!(f, "nullptr")
                } else {
                    Display::fmt(value, f)
                }
            }
            ExpressionKind::Identifier(value) => Display::fmt(value, f),
        }
    }
}

impl SourceFormatter for TraitCall {
    fn fmt_source(&self, f: &mut Formatter<'_>, depth: usize) -> fmt::Result {
        write!(
            f,
            "<{} as {}>::{}(",
            self.self_, self.trait_name, self.method
        )?;
        format_expressions(f, &self.params, depth)?;
        write!(f, ")")
    }
}

fn format_expressions(f: &mut Formatter<'_>, values: &[Expression], depth: usize) -> fmt::Result {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            write!(f, ", ")?;
        }
        value.fmt_source(f, depth)?;
    }
    Ok(())
}

fn intrinsic_name(kind: &IntrinsicKind) -> String {
    match kind {
        IntrinsicKind::PrimitiveCoersion(ty) => format!("into<{ty}>"),
        IntrinsicKind::PtrCastring(ty) => format!("ptr_into<{ty}>"),
        other => format!("{other:?}").to_ascii_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::SourceFormatter;

    #[test]
    fn formatted_module_is_valid_source_and_indents_nested_blocks() -> anyhow::Result<()> {
        let source = r#"
            import core::traits;
            lib nested {
                struct Pair { left: i32, right: i32 }
                fn max(value: i32) -> i32 {
                    let mut current: i32 = value;
                    if value > 0 {
                        return value;
                    } else {
                        return 0;
                    }
                }
            }
            methods Pair {
                fn first(self: Pair) -> i32 { return self.left; }
            }
        "#;
        let module = crate::parser::parse_module(source)?;
        let formatted = format!("{}", module.source(0));

        assert!(formatted.contains("            return value;"));
        assert!(formatted.contains("        let mut current: i32 = value;"));
        assert!(!formatted.contains("pub let"));
        crate::parser::parse_module(&formatted)?;
        Ok(())
    }
}
