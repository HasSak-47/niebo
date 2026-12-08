mod expressions;
mod type_handling;

use expressions::{handle_block_expression, handle_expression};
use type_handling::*;

use pest::{Parser, iterators::Pair};
use pest_derive::Parser;

use crate::{
    ast::{
        Attribute, Definition, DefinitionKind, Implementation, Import, TraitImplementation,
        Visibility,
        function::FunctionBuilder,
        module::{Module, ModuleKind},
        statements::Statement,
        traits::TraitBuilder,
    },
    general::{
        naming::{QualifiedName, QualifiedNameSegment},
        types::{templates::TemplateRes, typeid::TypeID},
    },
};

#[derive(Parser)]
#[grammar = "./pest/tokens.pest"]
pub struct TokenStream;

pub fn handle_param<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<(String, TypeID)> {
    assert_eq!(pair.as_rule(), Rule::param);
    let mut inner = pair.into_inner();

    let id_p = inner.next().unwrap();
    assert_eq!(id_p.as_rule(), Rule::identifier);

    let pt_p = inner.next().unwrap();
    assert_eq!(pt_p.as_rule(), Rule::type_expr);

    return Ok((id_p.as_str().to_string(), handle_type_expression(pt_p)?));
}

pub fn handle_params<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<(String, TypeID)>> {
    assert_eq!(pair.as_rule(), Rule::params);
    let inner = pair.into_inner();
    let mut v = Vec::new();

    for param in inner {
        let (ident, ty) = handle_param(param)?;
        v.push((ident, ty));
    }

    return Ok(v);
}

pub fn handle_fn_params<'a>(
    pair: Pair<'a, Rule>,
    mut builder: FunctionBuilder,
) -> anyhow::Result<FunctionBuilder> {
    assert_eq!(pair.as_rule(), Rule::fn_params);
    let mut inner = pair.into_inner();
    while let Some(i) = inner.next() {
        match i.as_rule() {
            Rule::param => {
                let (name, ty) = handle_param(i)?;
                builder = builder.add_param(name, ty);
            }
            Rule::varidic => {
                builder = builder.varidic();
            }
            _ => unreachable!(),
        }
    }

    return Ok(builder);
}

pub fn handle_template_res<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<TemplateRes> {
    assert_eq!(pair.as_rule(), Rule::template_def);
    let mut res = TemplateRes::default();
    for template in pair.into_inner() {
        assert_eq!(template.as_rule(), Rule::template_ident);
        let mut inner = template.into_inner();
        let ident = inner.next().unwrap().as_str().to_string();
        let restrictions = inner
            .map(handle_qualified_name)
            .collect::<anyhow::Result<Vec<_>>>()?;
        res.add_restriction(ident, restrictions);
    }
    Ok(res)
}

pub fn handle_fn_declaration<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<FunctionBuilder> {
    assert_eq!(pair.as_rule(), Rule::fn_declaration);
    let mut inner = pair.into_inner().into_iter();
    let mut attributes = Vec::new();
    while inner
        .peek()
        .is_some_and(|pair| pair.as_rule() == Rule::attribute)
    {
        attributes.push(handle_attribute(inner.next().unwrap())?);
    }
    let is_const = inner.peek().unwrap().as_rule() == Rule::constant_modifier;
    if is_const {
        inner.next();
    }

    let ident = inner.next().unwrap();
    assert_eq!(ident.as_rule(), Rule::identifier);
    let mut builder = FunctionBuilder::new(ident.as_str());
    for attribute in attributes {
        builder = builder.add_attribute(attribute);
    }
    if is_const {
        builder = builder.set_constant();
    }
    for item in inner {
        match item.as_rule() {
            Rule::template_def => {
                builder = builder.set_restriction(handle_template_res(item)?);
            }
            Rule::fn_params => {
                builder = handle_fn_params(item, builder)?;
            }
            Rule::type_expr => {
                builder = builder.set_ret_ty(handle_type_expression(item)?);
            }
            un => unreachable!("unexpected function declaration item: {un:?}"),
        }
    }

    Ok(builder)
}

pub fn handle_attribute(pair: Pair<'_, Rule>) -> anyhow::Result<Attribute> {
    assert_eq!(pair.as_rule(), Rule::attribute);
    let source = crate::ast::SourceInfo::from_pest_span(pair.as_span());
    let mut inner = pair.into_inner();
    let name = handle_qualified_name(inner.next().unwrap())?;
    let parameters = inner
        .next()
        .map(|parameters| {
            debug_assert_eq!(parameters.as_rule(), Rule::call_params);
            parameters
                .into_inner()
                .map(handle_expression)
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .transpose()?
        .unwrap_or_default();
    Ok(Attribute::new(name, parameters, source))
}

pub fn handle_let_declaration<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Statement> {
    assert_eq!(
        pair.as_rule(),
        Rule::let_declaration,
        "non let_declaration reached handle_let_declaration!"
    );

    let mut inner = pair.into_inner();

    let mutable = if let Rule::mutable_modifier = inner.peek().unwrap().as_rule() {
        inner.next();
        true
    } else {
        false
    };

    let ident = inner.next().unwrap().as_str();
    let ty = if let Rule::type_expr = inner.peek().unwrap().as_rule() {
        Some(handle_type_expression(inner.next().unwrap())?)
    } else {
        None
    };

    let expr = handle_expression(inner.next().unwrap())?;
    let var = Definition::variable(ident, expr, mutable, ty)?;

    return Ok(Statement::Definition(var));
}

pub fn handle_statement<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Statement> {
    assert_eq!(
        pair.as_rule(),
        Rule::statement,
        "non statement reached handle_statement!"
    );
    let source = crate::ast::SourceInfo::from_pest_span(pair.as_span());
    let mut inner = pair.into_inner();

    let next = inner.next().unwrap();
    return Ok(match next.as_rule() {
        Rule::expression => Statement::Expression(handle_expression(next)?),
        Rule::let_declaration => handle_let_declaration(next)?,
        Rule::return_statement => {
            let mut expr = next.into_inner();
            let value = expr.next().and_then(|k| handle_expression(k).ok());
            Statement::Return(value)
        }
        Rule::break_statement => {
            let mut break_ = next.into_inner();
            if let Some(name) = break_.next() {
                Statement::Break(Some(name.as_str().to_string()))
            } else {
                Statement::Break(None)
            }
        }
        Rule::import | Rule::const_definition | Rule::continue_statement => todo!(),
        un => unreachable!("{un:?}"),
    }
    .with_source(source));
}

pub fn handle_fn_definitions<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Definition> {
    assert_eq!(
        pair.as_rule(),
        Rule::fn_definition,
        "a non Rule::definition reached handle_definitions"
    );
    let mut inner = pair.into_inner();
    let declaration = inner.next().unwrap();
    let block = inner.next().unwrap();
    let function = handle_fn_declaration(declaration)?.set_body(handle_block_expression(block)?);

    return Ok(function.build_def());
}

pub fn handle_trait_definitions<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Definition> {
    assert_eq!(pair.as_rule(), Rule::trait_definition);
    let mut inner = pair.into_inner();
    let ident = inner.next().unwrap().as_str().to_string();
    let mut trait_ = TraitBuilder::new(ident);

    for item in inner {
        match item.as_rule() {
            Rule::template_def => {
                trait_ = trait_.set_template(handle_template_res(item)?);
            }
            Rule::trait_body => {
                let body = item.into_inner().next().unwrap();
                match body.as_rule() {
                    Rule::fn_declaration => {
                        let dec = handle_fn_declaration(body)?.build_dec();
                        if let DefinitionKind::FunctionDeclaration(function) = dec.kind {
                            trait_ = trait_
                                .add_function_declaration(dec.name.get(0).ident.clone(), function);
                        }
                    }
                    Rule::fn_definition => {
                        todo!()
                        // let def = handle_fn_definitions(body)?;
                        // if let DefinitionKind::FunctionDefinition(function) = def.kind {
                        //     functions.insert(def.name, function);
                        // }
                    }
                    Rule::type_declaration => {
                        let declaration = body.into_inner().next().unwrap();
                        if declaration.as_rule() != Rule::alias_declaration {
                            anyhow::bail!("only `type Name;` declarations are supported in traits");
                        }
                        let name = declaration
                            .into_inner()
                            .next()
                            .unwrap()
                            .as_str()
                            .to_string();
                        trait_ = trait_.add_associated_type(name);
                    }
                    Rule::type_definition => {
                        let definition = body.into_inner().next().unwrap();
                        if definition.as_rule() != Rule::alias_definition {
                            anyhow::bail!(
                                "only `type Name = Type;` definitions are supported in traits"
                            );
                        }
                        let mut definition = definition.into_inner();
                        let name = definition.next().unwrap().as_str().to_string();
                        let default = handle_type_expression(definition.next().unwrap())?;
                        trait_ = trait_.add_associated_type_default(name, default);
                    }
                    un => unreachable!("{un:?}"),
                }
            }
            un => unreachable!("{un:?}"),
        }
    }

    Ok(trait_.build_def())
}

pub fn handle_path_ident<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<QualifiedNameSegment> {
    assert_eq!(pair.as_rule(), Rule::ident_root);
    let mut inner = pair.into_inner();
    let ident = inner.next().unwrap().as_str().to_string();
    let template_spec = inner
        .next()
        .map(|specialization| {
            specialization
                .into_inner()
                .map(handle_type_expression)
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .transpose()?
        .unwrap_or_default();

    return Ok(QualifiedNameSegment {
        ident,
        template_spec,
    });
}

pub fn handle_qualified_name<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<QualifiedName> {
    let inner = pair.into_inner();
    let next = inner.peek().unwrap();

    if let Rule::rel_path = next.as_rule() {
        todo!("handle relative paths...");
    }

    let mut path = QualifiedName::new();
    for ident in inner {
        path.add_segment(handle_path_ident(ident)?);
    }

    return Ok(path);
}

pub fn handle_import_path<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<QualifiedName>> {
    assert_eq!(pair.as_rule(), Rule::import_path);

    let inner = pair.into_inner().next().unwrap();
    return match inner.as_rule() {
        Rule::path => Ok(vec![handle_qualified_name(inner)?]),
        Rule::grouped_import_path => handle_grouped_import_path(inner),
        _ => unreachable!(),
    };
}

pub fn handle_grouped_import_path<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<QualifiedName>> {
    assert_eq!(pair.as_rule(), Rule::grouped_import_path);

    let mut inner = pair.into_inner();
    let prefix = handle_qualified_name(inner.next().unwrap())?;
    let group = inner.next().unwrap();
    assert_eq!(group.as_rule(), Rule::import_group);

    let mut imports = Vec::new();
    for segment in group.into_inner() {
        let mut path = prefix.clone();
        path.add_segment(handle_path_ident(segment)?);
        imports.push(path);
    }

    return Ok(imports);
}

pub fn handle_implementation<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Implementation> {
    assert_eq!(pair.as_rule(), Rule::implementation);
    let mut inner = pair.into_inner();
    let target = handle_qualified_name(inner.next().unwrap())?;
    let mut definitions = Vec::new();

    for function in inner {
        definitions.push(handle_fn_definitions(function)?);
    }

    return Ok(Implementation {
        target,
        definitions,
    });
}

pub fn handle_trait_implementation<'a>(
    pair: Pair<'a, Rule>,
) -> anyhow::Result<TraitImplementation> {
    assert_eq!(pair.as_rule(), Rule::trait_implementation);
    let mut inner = pair.into_inner();
    let first = inner.next().unwrap();
    let (templates, target_pair) = if first.as_rule() == Rule::template_def {
        (handle_template_res(first)?, inner.next().unwrap())
    } else {
        (TemplateRes::default(), first)
    };
    let target = handle_type_expression(target_pair)?;
    let trait_path = handle_qualified_name(inner.next().unwrap())?;
    let mut definitions = Vec::new();

    for item in inner {
        let body = item.into_inner().next().unwrap();
        definitions.push(match body.as_rule() {
            Rule::fn_definition => handle_fn_definitions(body)?,
            Rule::type_definition => handle_type_definitions(body)?,
            un => unreachable!("{un:?}"),
        });
    }

    Ok(TraitImplementation {
        trait_path,
        target,
        templates,
        definitions,
    })
}

pub fn handle_module_definition<'a>(
    pair: Pair<'a, Rule>,
    namespace: &QualifiedName,
) -> anyhow::Result<Definition> {
    assert_eq!(pair.as_rule(), Rule::module_definition);
    let mut inner = pair.into_inner();
    let ident = inner.next().unwrap().as_str().to_string();
    let name = namespace.joined(ident);
    let md = if let Some(stream) = inner.next() {
        parse_stream(stream, &name)?
    } else {
        let mut md = Module::new();
        md.kind = ModuleKind::ExFile;
        md
    };

    let mut definition = Definition::module("", md);
    definition.name = name;
    return Ok(definition);
}

pub fn handle_definition<'a>(
    pair: Pair<'a, Rule>,
    namespace: &QualifiedName,
) -> anyhow::Result<Definition> {
    assert_eq!(
        pair.as_rule(),
        Rule::definition,
        "a non Rule::definition reached handle_definitions"
    );
    let source = crate::ast::SourceInfo::from_pest_span(pair.as_span());
    let mut inner = pair.into_inner();

    let vis = if let Rule::visibility = inner.peek().unwrap().as_rule() {
        // TODO: handle global public vs module public
        inner.next();
        Visibility::Private
    } else {
        Visibility::Private
    };

    let next = inner.next().unwrap();
    let mut definition = match next.as_rule() {
        Rule::type_definition => handle_type_definitions(next),
        Rule::fn_definition => handle_fn_definitions(next),
        Rule::fn_declaration => Ok(handle_fn_declaration(next)?.build_dec()),
        Rule::trait_definition => handle_trait_definitions(next),
        Rule::module_definition => handle_module_definition(next, namespace),
        un => unreachable!("{un:?}"),
    }?;
    definition.visibility = vis;
    let local_name = definition.name.last().unwrap().clone();
    definition.name = namespace.joined(local_name);
    definition.source = source;
    return Ok(definition);
}

pub fn handle_c_imports<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<Import>> {
    let inner = pair.into_inner().next().unwrap();
    assert_eq!(inner.as_rule(), Rule::import_path);

    return Ok(handle_import_path(inner)?
        .into_iter()
        .map(Import::c_import)
        .collect());
}

pub fn handle_niebo_imports<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<Import>> {
    let inner = pair.into_inner().next().unwrap();
    assert_eq!(inner.as_rule(), Rule::import_path);

    return Ok(handle_import_path(inner)?
        .into_iter()
        .map(Import::niebo_import)
        .collect());
}

pub fn handle_imports<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<Import>> {
    let inner = pair.into_inner().next().unwrap();
    return match inner.as_rule() {
        Rule::c_import => handle_c_imports(inner),
        Rule::niebo_import => handle_niebo_imports(inner),
        _ => unreachable!(),
    };
}

fn parse_stream(pair: Pair<'_, Rule>, namespace: &QualifiedName) -> anyhow::Result<Module> {
    assert_eq!(pair.as_rule(), Rule::stream);
    let mut md = Module::new();
    for t in pair.into_inner() {
        match t.as_rule() {
            Rule::definition => {
                md.definitions.push(handle_definition(t, namespace)?);
            }
            Rule::import => {
                md.imports.extend(handle_imports(t)?);
            }
            Rule::impls => {
                let def = t.into_inner().next().unwrap();
                match def.as_rule() {
                    Rule::implementation => md.impls.push(handle_implementation(def)?),
                    Rule::trait_implementation => {
                        md.trait_impls.push(handle_trait_implementation(def)?)
                    }
                    un => unreachable!("{un:?}"),
                }
            }
            un => unreachable!("{un:?}"),
        }
    }

    return Ok(md);
}

pub fn parse_module_with_namespace<S: AsRef<str>>(
    txt: S,
    namespace: &QualifiedName,
) -> anyhow::Result<Module> {
    parse_module_with_source(txt, namespace, None)
}

pub fn parse_module_with_namespace_and_source<S: AsRef<str>, P: AsRef<std::path::Path>>(
    txt: S,
    namespace: &QualifiedName,
    source: P,
) -> anyhow::Result<Module> {
    parse_module_with_source(txt, namespace, Some(source.as_ref()))
}

fn parse_module_with_source<S: AsRef<str>>(
    txt: S,
    namespace: &QualifiedName,
    source: Option<&std::path::Path>,
) -> anyhow::Result<Module> {
    let mut parsed = TokenStream::parse(Rule::module, txt.as_ref()).map_err(|error| {
        if let Some(source) = source {
            error.with_path(&source.display().to_string())
        } else {
            error
        }
    })?;
    let stream = parsed.next().unwrap().into_inner().next().unwrap();
    parse_stream(stream, namespace)
}

pub fn parse_module<S: AsRef<str>>(txt: S) -> anyhow::Result<Module> {
    parse_module_with_namespace(txt, &QualifiedName::new())
}

#[cfg(test)]
mod test {
    use anyhow::bail;

    use super::*;
    use crate::{
        ast::expressions::{intrinsic::IntrinsicKind, literal::*, operations::*, *},
        general::types::{templates::Restriction, typeid::TypeIDKind},
    };
    #[test]
    fn test_primitive_types() -> anyhow::Result<()> {
        let k = TokenStream::parse(Rule::type_expr, "*const i32")?
            .next()
            .unwrap();
        assert_eq!(k.as_rule(), Rule::type_expr);
        let parsed = handle_type_expression(k)?;
        let expected = TypeID::pointer(TypeID::int());

        assert!(parsed == expected, "{parsed:?} != {expected:?}");

        Ok(())
    }

    #[test]
    fn self_type_is_not_a_named_type() -> anyhow::Result<()> {
        let self_type = TokenStream::parse(Rule::type_expr, "Self")?.next().unwrap();
        assert_eq!(handle_type_expression(self_type)?, TypeID::self_());

        let qualified = TokenStream::parse(Rule::type_expr, "some_module::Self")?
            .next()
            .unwrap();
        assert_eq!(
            handle_type_expression(qualified)?,
            TypeID::named(QualifiedName::from("some_module::Self"))
        );

        Ok(())
    }

    #[test]
    fn self_associated_type_is_a_projection() -> anyhow::Result<()> {
        let projection = TokenStream::parse(Rule::type_expr, "Self::Output")?
            .next()
            .unwrap();
        assert_eq!(
            handle_type_expression(projection)?,
            TypeID::associated(TypeID::self_(), "Output", None)
        );

        Ok(())
    }
    #[test]
    fn test_operator_precedence_1() -> anyhow::Result<()> {
        let k = TokenStream::parse(Rule::expression, "a().b + c.d()")?
            .next()
            .unwrap();
        assert_eq!(k.as_rule(), Rule::expression);
        let parsed = handle_expression(k)?;

        let expected = Expression::binary_operation(
            BinaryOperator::Addition,
            Expression::member_access(Expression::call(Expression::identifier("a"), vec![]), "b"),
            Expression::method_call(Expression::identifier("c"), "d", vec![]),
        );

        assert!(parsed == expected, "{parsed} != {expected}");

        return Ok(());
    }
    #[test]
    fn test_operator_precedence_2() -> anyhow::Result<()> {
        let k = TokenStream::parse(Rule::expression, "&a as *mut i32")?
            .next()
            .unwrap();
        assert_eq!(k.as_rule(), Rule::expression);
        let parsed = handle_expression(k)?;

        let expected = Expression::casting_expression(
            Expression::unary_operation(UnaryOperator::Ref, Expression::identifier("a")),
            TypeID::mutable_pointer(TypeID::int()),
        );

        assert!(parsed == expected, "{parsed} != {expected}");

        return Ok(());
    }

    #[test]
    fn test_mutable_reference_expression() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "&mut value")?
            .next()
            .unwrap();

        assert_eq!(
            handle_expression(expression)?,
            Expression::unary_operation(UnaryOperator::MutableRef, Expression::identifier("value"),)
        );
        Ok(())
    }

    #[test]
    fn test_member_access() -> anyhow::Result<()> {
        //  TODO: check that the postfix is correct
        // expression postfix:call postfix:access postfix:call
        let access = TokenStream::parse(Rule::expression, "(a().b)(10)")?;
        let exp = handle_expression(access.into_iter().next().unwrap())?;

        if let ExpressionKind::Call(call) = &*exp.kind {
            if let ExpressionKind::MemberAccess(member) = &*call.called.kind {
                assert!(member.member == QualifiedNameSegment::from("b"));
                if let ExpressionKind::Call(called2) = &*member.object.kind {
                    assert!(matches!(
                        &*called2.called.kind,
                        ExpressionKind::Identifier(_)
                    ))
                } else {
                    bail!("b was not a member access from a()")
                }
            } else {
                bail!("called was not (a().b)")
            }
        } else {
            bail!("there was no (a().b)(10) call! got {exp:?}")
        }

        return Ok(());
    }

    #[test]
    fn test_method_call() -> anyhow::Result<()> {
        //  TODO: check that the postfix is correct
        // expression postfix:call postfix:access postfix:call
        let access = TokenStream::parse(Rule::expression, "a().b(10)")?;
        let exp = handle_expression(access.into_iter().next().unwrap())?;

        if let ExpressionKind::MethodCall(method) = &*exp.kind {
            assert!(method.method == QualifiedNameSegment::from("b"));
            if let ExpressionKind::Call(called2) = &*method.object.kind {
                assert!(matches!(
                    &*called2.called.kind,
                    ExpressionKind::Identifier(_)
                ))
            } else {
                bail!("b(10) was not a method call from a()")
            }
        } else {
            bail!("there was no a().b(10) method call!")
        }

        return Ok(());
    }

    #[test]
    fn test_functions() -> anyhow::Result<()> {
        TokenStream::parse(
            Rule::fn_definition,
            "fn main() -> i32 {
    let i = 0;
    while i < 10 {
        i++;
    }
    return 0;
}",
        )?;
        TokenStream::parse(Rule::ident_root, "a: A<T>, b: B, c: B<T: S<T>>")?;

        return Ok(());
    }

    #[test]
    fn function_declaration_retains_const_and_varidic_flags() -> anyhow::Result<()> {
        let pair = TokenStream::parse(
            Rule::fn_declaration,
            "const fn printf(format: *const u8, ...) -> i32",
        )?
        .next()
        .unwrap();
        let builder = handle_fn_declaration(pair)?;
        assert!(builder.constant);
        assert!(builder.varidic);
        assert_eq!(builder.params.len(), 1);

        let DefinitionKind::FunctionDeclaration(declaration) = builder.build_dec().kind else {
            unreachable!()
        };
        assert!(declaration.constant);
        assert!(declaration.varidic);
        let TypeIDKind::Function(function_ty) = declaration.into_type().kind else {
            unreachable!()
        };
        assert!(function_ty.varidic);

        let pair = TokenStream::parse(Rule::fn_declaration, "fn log(...)")?
            .next()
            .unwrap();
        let builder = handle_fn_declaration(pair)?;
        assert!(!builder.constant);
        assert!(builder.varidic);
        assert!(builder.params.is_empty());

        Ok(())
    }

    #[test]
    fn generic_function_declaration_retains_template_and_return_type() -> anyhow::Result<()> {
        let pair =
            TokenStream::parse(Rule::fn_declaration, "fn identity<T>(value: *const T) -> T")?
                .next()
                .unwrap();
        let declaration = handle_fn_declaration(pair)?.build_dec();
        let DefinitionKind::FunctionDeclaration(declaration) = declaration.kind else {
            unreachable!()
        };

        assert_eq!(declaration.template.restricted[0].name, "T");
        assert_eq!(
            declaration.parameters[0].1,
            TypeID::pointer(TypeID::named(QualifiedName::from("T")))
        );
        assert_eq!(
            declaration.return_ty,
            Some(TypeID::named(QualifiedName::from("T")))
        );
        Ok(())
    }

    #[test]
    fn test_params() -> anyhow::Result<()> {
        TokenStream::parse(Rule::ident_root, "a: A, b: B, c: B")?;
        TokenStream::parse(Rule::ident_root, "a: A<T>, b: B, c: B<T: S<T>>")?;

        return Ok(());
    }

    #[test]
    fn test_traits() -> anyhow::Result<()> {
        TokenStream::parse(
            Rule::definition,
            "inter TestTrait<T: A<T>>{\n\ttype DeclaredType = T;\n\ttype DefinedType = T;\n\tfn func() -> Type;\n}",
        )?;

        TokenStream::parse(
            Rule::trait_definition,
            "inter testTrait<T: Add<T>>{
    type TestType = i32;
    
    fn test_function<T: Add<T>>(t: T) -> T ;
}",
        )?;

        let definition = TokenStream::parse(
            Rule::definition,
            "inter Iterator { type Item; type Fallback = i32; fn next() -> Self::Item; }",
        )?
        .next()
        .unwrap();
        let definition = handle_definition(definition, &QualifiedName::new())?;
        let DefinitionKind::Trait(trait_) = definition.kind else {
            unreachable!()
        };
        assert_eq!(trait_.associated_types["Item"].default, None);
        assert_eq!(
            trait_.associated_types["Fallback"].default,
            Some(TypeID::int())
        );
        assert_eq!(
            trait_.functions["next"].return_ty,
            Some(TypeID::associated(TypeID::self_(), "Item", None))
        );

        return Ok(());
    }

    #[test]
    fn test_extend_impl() -> anyhow::Result<()> {
        let pair = TokenStream::parse(
            Rule::trait_implementation,
            "extend Vec2 as Add<Vec2> {
    type Output = Vec2;
    fn add(other: Vec2) -> Vec2 {
        return self;
    }
}",
        )?
        .next()
        .unwrap();
        let implementation = handle_trait_implementation(pair)?;
        assert!(implementation.templates.is_empty());
        assert_eq!(
            implementation.target,
            TypeID::named(QualifiedName::from("Vec2"))
        );
        assert_eq!(implementation.trait_path.get(0).ident, "Add");
        assert_eq!(
            *implementation
                .trait_path
                .get(0)
                .template_spec
                .get(0)
                .unwrap(),
            TypeID::named(QualifiedName::from("Vec2"))
        );
        assert!(matches!(
            implementation.definitions[0].kind,
            DefinitionKind::Type(_)
        ));

        let pair = TokenStream::parse(
            Rule::trait_implementation,
            "extend<T: Copy> *const T as Eq {
                fn eq(self: *const T, other: *const T) -> bool { return true; }
            }",
        )?
        .next()
        .unwrap();
        let implementation = handle_trait_implementation(pair)?;
        assert_eq!(
            implementation.templates,
            TemplateRes {
                restricted: vec![Restriction {
                    name: "T".to_string(),
                    restrictions: vec![QualifiedName::from("Copy")]
                }]
            }
        );
        assert_eq!(
            implementation.target,
            TypeID::pointer(TypeID::named(QualifiedName::from("T")))
        );
        assert_eq!(implementation.trait_path, QualifiedName::from("Eq"));

        Ok(())
    }
    #[test]
    fn test_idents() -> anyhow::Result<()> {
        TokenStream::parse(Rule::stream, "")?;
        TokenStream::parse(Rule::ident_root, "test_ident<T: A<T>, U: B>")?;
        TokenStream::parse(Rule::ident_root, "test_ident")?;

        TokenStream::parse(
            Rule::fn_declaration,
            "fn test_fn_declaration(t: T, u: U) -> U",
        )?;
        TokenStream::parse(
            Rule::fn_declaration,
            "fn test_fn_declaration_template<T: global::A<T> >(t: T, u: U) -> U",
        )?;
        return Ok(());
    }

    #[test]
    fn test_call_expression() -> anyhow::Result<()> {
        TokenStream::parse(Rule::expression, "printf(\"%d\", i)")?;

        Ok(())
    }

    #[test]
    fn parsed_nodes_retain_source_positions() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "\n  value")?
            .next()
            .unwrap();
        let expression = handle_expression(expression)?;

        assert_eq!(expression.source.span, 0..8);
        assert_eq!((expression.source.line, expression.source.column), (1, 1));
        Ok(())
    }

    #[test]
    fn test_intrinsic_expression() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "@add(self, other)")?
            .next()
            .unwrap();
        let parsed = handle_expression(expression)?;

        match parsed.kind.as_ref() {
            ExpressionKind::Intrinsic(intrinsic) => {
                assert_eq!(intrinsic.kind, IntrinsicKind::Add);
                assert_eq!(intrinsic.parameters.len(), 2);
            }
            other => panic!("expected intrinsic expression, got {other:?}"),
        }

        Ok(())
    }

    #[test]
    fn test_conversion_intrinsic_expression() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "@into<i32>(self)")?
            .next()
            .unwrap();
        let parsed = handle_expression(expression)?;

        match parsed.kind.as_ref() {
            ExpressionKind::Intrinsic(intrinsic) => {
                assert_eq!(
                    intrinsic.kind,
                    IntrinsicKind::PrimitiveCoersion(TypeID::int_p(32))
                );
                assert_eq!(intrinsic.parameters.len(), 1);
            }
            other => panic!("expected intrinsic expression, got {other:?}"),
        }

        Ok(())
    }

    #[test]
    fn test_neg_intrinsic_expression() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "@neg(self)")?
            .next()
            .unwrap();
        let parsed = handle_expression(expression)?;

        match parsed.kind.as_ref() {
            ExpressionKind::Intrinsic(intrinsic) => {
                assert_eq!(intrinsic.kind, IntrinsicKind::Neg);
                assert_eq!(intrinsic.parameters.len(), 1);
            }
            other => panic!("expected intrinsic expression, got {other:?}"),
        }

        Ok(())
    }

    #[test]
    fn test_copy_intrinsic_expression() -> anyhow::Result<()> {
        let expression = TokenStream::parse(Rule::expression, "@copy(self)")?
            .next()
            .unwrap();
        let parsed = handle_expression(expression)?;

        match parsed.kind.as_ref() {
            ExpressionKind::Intrinsic(intrinsic) => {
                assert_eq!(intrinsic.kind, IntrinsicKind::Copy);
                assert_eq!(intrinsic.parameters.len(), 1);
            }
            other => panic!("expected intrinsic expression, got {other:?}"),
        }

        Ok(())
    }

    #[test]
    fn test_grouped_header_import() -> anyhow::Result<()> {
        let module = parse_module("header stdio::{printf, scanf, };\n")?;

        assert_eq!(module.imports.len(), 2);
        assert!(module.imports.iter().all(|import| import.c_import));
        assert_eq!(format!("{:?}", module.imports[0].path), "stdio::printf");
        assert_eq!(format!("{:?}", module.imports[1].path), "stdio::scanf");

        Ok(())
    }

    #[test]
    fn test_grouped_niebo_import() -> anyhow::Result<()> {
        let module = parse_module("import core::{i32, traits, };\n")?;

        assert_eq!(module.imports.len(), 2);
        assert!(module.imports.iter().all(|import| !import.c_import));
        assert_eq!(format!("{:?}", module.imports[0].path), "core::i32");
        assert_eq!(format!("{:?}", module.imports[1].path), "core::traits");

        Ok(())
    }

    #[test]
    fn definitions_are_qualified_by_nested_modules() -> anyhow::Result<()> {
        let namespace = QualifiedName::from("project");
        let module = parse_module_with_namespace(
            "lib foo { lib bar { inter Baz { fn baz(self: Self) -> Self; } } }",
            &namespace,
        )?;

        let foo = &module.definitions[0];
        assert_eq!(foo.name.to_string(), "project::foo");
        let DefinitionKind::Module(foo_module) = &foo.kind else {
            unreachable!()
        };
        let bar = &foo_module.definitions[0];
        assert_eq!(bar.name.to_string(), "project::foo::bar");
        let DefinitionKind::Module(bar_module) = &bar.kind else {
            unreachable!()
        };
        assert_eq!(
            bar_module.definitions[0].name.to_string(),
            "project::foo::bar::Baz"
        );

        Ok(())
    }

    #[test]
    fn module_parse_errors_include_the_source_path() {
        let error = parse_module_with_namespace_and_source(
            "fn broken( {",
            &QualifiedName::new(),
            "src/broken.nb",
        )
        .unwrap_err();
        let rendered = error.to_string();
        assert!(rendered.contains("src/broken.nb"), "{rendered}");
        assert!(rendered.contains("1:"), "{rendered}");
    }

    #[test]
    fn test_string_escape_newline() -> anyhow::Result<()> {
        let expr = TokenStream::parse(Rule::expression, "\"a\\nb\"")?
            .next()
            .unwrap();
        let parsed = handle_expression(expr)?;

        let expected = Expression::literal(Literal::string("a\nb"));
        assert_eq!(parsed, expected);

        Ok(())
    }

    #[test]
    fn parses_attributes_on_functions_and_methods() -> anyhow::Result<()> {
        let module = parse_module(
            r#"
            @inline()
            @export("run", 2)
            fn run() {}

            inter Runnable {
                @required("runtime")
                fn execute(value: i32) -> i32;
            }

            methods Worker {
                @cold()
                fn stop() {}
            }

            extend Worker as Runnable {
                @optimized(3)
                fn execute(value: i32) -> i32 { return value; }
            }
            "#,
        )?;

        let DefinitionKind::FunctionDefinition(function) = &module.definitions[0].kind else {
            panic!()
        };
        assert_eq!(function.decl.attributes.len(), 2);
        assert_eq!(
            function.decl.attributes[0].name,
            QualifiedName::from("inline")
        );
        assert!(function.decl.attributes[0].parameters.is_empty());
        assert_eq!(
            function.decl.attributes[1].name,
            QualifiedName::from("export")
        );
        assert_eq!(function.decl.attributes[1].parameters.len(), 2);

        let DefinitionKind::Trait(trait_) = &module.definitions[1].kind else {
            panic!()
        };
        assert_eq!(
            trait_.functions["execute"].attributes[0].name,
            QualifiedName::from("required")
        );
        let DefinitionKind::FunctionDefinition(method) = &module.impls[0].definitions[0].kind
        else {
            panic!()
        };
        assert_eq!(method.decl.attributes[0].name, QualifiedName::from("cold"));
        let DefinitionKind::FunctionDefinition(implementation) =
            &module.trait_impls[0].definitions[0].kind
        else {
            panic!()
        };
        assert_eq!(
            implementation.decl.attributes[0].name,
            QualifiedName::from("optimized")
        );
        Ok(())
    }

    #[test]
    fn test_break() -> anyhow::Result<()> {
        let mut stream = TokenStream::parse(
            Rule::block_expression,
            "{
    scanf(\"%d\", &i);

    if i == 0{
        printf(\"exiting...\");
        break;
    }
}",
        )?
        .next()
        .unwrap()
        .into_inner();

        stream.next().unwrap();
        let statement_if_ = stream.next().unwrap();
        let expression_if_ = statement_if_.into_inner().next().unwrap();
        let mut if_ = expression_if_.into_inner().next().unwrap().into_inner();
        let if_con = if_.next().unwrap();
        assert_eq!(if_con.as_rule(), Rule::expression);
        let if_then = if_.next().unwrap();
        assert_eq!(if_then.as_rule(), Rule::block_expression);
        let exp = handle_block_expression(if_then)?;
        if let crate::ast::statements::StatementKind::Break(None) = &exp.statements[1].kind {
            return Ok(());
        }
        anyhow::bail!("break statement not found");
    }

    #[test]
    fn test_min_clike() -> anyhow::Result<()> {
        TokenStream::parse(
            Rule::module,
            "header stdio::printf;

type TestType = i32;

fn main() -> i32 {
    let i = 0;
    while i < 10 {
        printf(\"%d\", i);
        i = i + 1;
    }
    return 0;
} ",
        )?;

        return Ok(());
    }
}
