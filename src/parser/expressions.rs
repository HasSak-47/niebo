use super::{Rule, handle_qualified_name, handle_statement, handle_type_expression};

use pest::iterators::Pair;
use std::str::FromStr;

use crate::{
    ast::expressions::{
        Expression, ExpressionKind,
        block::Block,
        conditional::{Conditional, ConditionalBuilder},
        init::StructInit,
        intrinsic::IntrinsicKind,
        literal::Literal,
        loops::{LoopExpression, WhileLoop},
        operations::{BinaryOperator, UnaryOperation, UnaryOperator},
    },
    general::{naming::QualifiedNameSegment, types::typeid::TypeID},
};

fn handle_index_access_postfix<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Expression> {
    assert_eq!(
        pair.as_rule(),
        Rule::index_access_postfix,
        "a non Rule::index_access_postfix reached handle_index_access_postfix"
    );
    let mut inner = pair.into_inner();
    let member = inner.next().unwrap();
    return Ok(handle_expression(member)?);
}

fn handle_method_call_postfix<'a>(
    pair: Pair<'a, Rule>,
) -> anyhow::Result<(QualifiedNameSegment, Vec<Expression>)> {
    assert_eq!(
        pair.as_rule(),
        Rule::method_call_postfix,
        "a non Rule::method_call_postfix reached handle_member_access_postfix"
    );

    let mut inner = pair.into_inner();

    // WARN: leaky interface bad!!
    let method = QualifiedNameSegment::from(inner.next().unwrap().as_str());

    let next = inner.next();
    if let None = next {
        return Ok((method, vec![]));
    }

    let inner = next.unwrap().into_inner();

    let mut params = Vec::new();
    for innr in inner {
        params.push(handle_expression(innr)?);
    }

    return Ok((method, params));
}

fn handle_member_access_postfix<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<QualifiedNameSegment> {
    assert_eq!(
        pair.as_rule(),
        Rule::member_access_postfix,
        "a non Rule::member_access_postfix reached handle_member_access_postfix"
    );
    let mut inner = pair.into_inner();
    let member = inner.next().unwrap();
    return Ok(QualifiedNameSegment::from(member.as_str()));
}

fn handle_assignment_expression_postfix<'a>(
    prefix: Expression,
    pair: Pair<'a, Rule>,
) -> anyhow::Result<Expression> {
    assert_eq!(
        pair.as_rule(),
        Rule::assignment_expression_postfix,
        "a non Rule::assignment_expression_postfix reached handle_assigment_operation_postfix"
    );
    let mut inner = pair.into_inner();
    return Ok(handle_expression(inner.next().unwrap())?);
}

fn handle_call_expression_postfix<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<Expression>> {
    assert_eq!(
        pair.as_rule(),
        Rule::call_postfix,
        "a non Rule::call_postfix reached handle_call_expression_postfix"
    );
    let a = pair.into_inner().next();
    if a.is_none() {
        return Ok(vec![]);
    }
    let inner = a.unwrap().into_inner();
    let mut params = Vec::new();
    for innr in inner {
        params.push(handle_expression(innr)?);
    }

    return Ok(params);
}

fn handle_call_params<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Vec<Expression>> {
    assert_eq!(
        pair.as_rule(),
        Rule::call_params,
        "a non Rule::call_params reached handle_call_params"
    );

    let mut params = Vec::new();
    for innr in pair.into_inner() {
        params.push(handle_expression(innr)?);
    }

    Ok(params)
}

fn handle_intrinsic_expression<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Expression> {
    assert_eq!(
        pair.as_rule(),
        Rule::intrinsic_expression,
        "a non Rule::intrinsic_expression reached handle_intrinsic_expression"
    );

    let mut inner = pair.into_inner();
    let kind = IntrinsicKind::from_str(inner.next().unwrap().as_str())?;
    let parameters = match inner.next() {
        Some(params) => handle_call_params(params)?,
        None => Vec::new(),
    };

    Ok(Expression::intrinsic(kind, parameters))
}

fn handle_unary_expression_postfix<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<UnaryOperator> {
    assert_eq!(
        pair.as_rule(),
        Rule::unary_expression_postfix,
        "a non Rule::unary_expression_postfix reached handle_unary_expression_postfix"
    );

    let mut inner = pair.into_inner();
    let oper = inner.next().unwrap();
    let operator = match &oper.as_rule() {
        Rule::unary_return_error_postfix => UnaryOperator::EarlyRet,
        Rule::unary_increase_postfix => UnaryOperator::Increase,
        Rule::unary_decrease_postfix => UnaryOperator::Decrease,
        un => unreachable!("{un:?}"),
    };

    return Ok(operator);
}

fn handle_binary_expression_postfix<'a>(
    pair: Pair<'a, Rule>,
) -> anyhow::Result<(BinaryOperator, Expression)> {
    assert_eq!(
        pair.as_rule(),
        Rule::binary_expression_postfix,
        "a non Rule::binary_expression_postfix reached handle_binary_expression_postfix"
    );

    let mut inner = pair.into_inner();
    let oper = inner.next().unwrap();
    let operator = match &oper.as_rule() {
        Rule::boolean_or => BinaryOperator::BitwiseOr,
        Rule::boolean_and => BinaryOperator::BitwiseAnd,
        Rule::boolean_leq => BinaryOperator::LesserOrEqual,
        Rule::boolean_geq => BinaryOperator::GreaterOrEqual,
        Rule::boolean_le => BinaryOperator::Lesser,
        Rule::boolean_ge => BinaryOperator::Greater,
        Rule::boolean_eq => BinaryOperator::Equal,
        Rule::boolean_neq => BinaryOperator::NotEqual,
        Rule::bitwise_and => BinaryOperator::BitwiseAnd,
        Rule::bitwise_or => BinaryOperator::BitwiseOr,
        Rule::bitwise_xor => BinaryOperator::BitwiseXor,
        Rule::arithmetic_add => BinaryOperator::Addition,
        Rule::arithmetic_sub => BinaryOperator::Substraction,
        Rule::arithmetic_mul => BinaryOperator::Multiplication,
        Rule::arithmetic_div => BinaryOperator::Division,
        Rule::arithmetic_mod => BinaryOperator::Module,
        un => unreachable!("{un:?}"),
    };
    let exp = handle_expression(oper.into_inner().next().unwrap())?;

    return Ok((operator, exp));
}

fn unescape_string_literal(raw: &str) -> String {
    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();

    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }

    out
}

pub fn handle_block_expression<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Block> {
    assert_eq!(
        pair.as_rule(),
        Rule::block_expression,
        "a non Rule::block_expression reached handle_definitions"
    );
    let inner = pair.into_inner();
    let mut block = Block::new();
    for stmt in inner {
        block.add_statement(handle_statement(stmt)?);
    }

    return Ok(block);
}

fn handle_if_expression<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Conditional> {
    assert_eq!(
        pair.as_rule(),
        Rule::if_expression,
        "a non Rule::if_expression reached handle_if_expression"
    );
    let mut inner = pair.into_inner();
    let cond = inner.next().unwrap();
    let then = inner.next().unwrap();
    let mut cond = ConditionalBuilder::new(
        handle_expression(cond)?,
        Expression::block(handle_block_expression(then)?),
    );
    if let Some(else_) = inner.next() {
        cond = cond.set_else(Expression::block(handle_block_expression(else_)?));
    }

    return Ok(cond.build());
}

fn handle_loop_expression<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<LoopExpression> {
    assert_eq!(
        pair.as_rule(),
        Rule::loop_expression,
        "a non Rule::loop_expression reached handle_loop_expression"
    );
    let mut inner = pair.into_inner();
    let next = inner.next().unwrap();
    let mut ident = String::new();
    let body = match next.as_rule() {
        Rule::identifier => {
            ident = next.as_str().to_string();
            inner.next().unwrap()
        }
        Rule::expression => next,
        u => unreachable!("{u:?}"),
    };
    let mut exp = LoopExpression::new(Expression::block(handle_block_expression(body)?));

    if !ident.is_empty() {
        exp.label = Some(ident);
    }
    return Ok(exp);
}

#[derive(Debug)]
enum Operation {
    Call(Vec<Expression>),
    Assign(Expression),
    Access(QualifiedNameSegment),
    Method(QualifiedNameSegment, Vec<Expression>),
    Index(Expression),
    Unary(UnaryOperator),
    Binary(BinaryOperator),
    Casting(TypeID),
}

impl PartialEq for Operation {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Operation::Call(_), Operation::Call(_)) => true,
            (Operation::Access(a), Operation::Access(b)) => a == b,
            (Operation::Unary(a), Operation::Unary(b)) => a == b,
            (Operation::Binary(a), Operation::Binary(b)) => a == b,
            _ => false,
        }
    }
}

impl PartialOrd for Operation {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(match (self, other) {
            (Operation::Assign(_), _) => std::cmp::Ordering::Equal,
            (Operation::Index(_), _) => std::cmp::Ordering::Equal,

            (Operation::Call(_), Operation::Binary(_)) => std::cmp::Ordering::Greater,
            (Operation::Call(_), _) => std::cmp::Ordering::Equal,

            (Operation::Method(_, _), Operation::Binary(_)) => std::cmp::Ordering::Greater,
            (Operation::Method(_, _), _) => std::cmp::Ordering::Equal,

            (Operation::Access(_), Operation::Binary(_)) => std::cmp::Ordering::Greater,
            (Operation::Access(_), _) => std::cmp::Ordering::Equal,

            (Operation::Unary(a), Operation::Unary(b)) => a.cmp(b),
            (Operation::Unary(_), Operation::Binary(_)) => std::cmp::Ordering::Greater,
            (Operation::Unary(_), Operation::Casting(_)) => std::cmp::Ordering::Greater,
            (Operation::Unary(_), _) => std::cmp::Ordering::Equal,

            (Operation::Binary(a), Operation::Binary(b)) => a.cmp(b),
            (Operation::Binary(_), Operation::Casting(_)) => std::cmp::Ordering::Greater,
            (Operation::Binary(_), _) => std::cmp::Ordering::Less,

            (Operation::Casting(_), _) => std::cmp::Ordering::Equal,
        })
    }
}

#[derive(Debug)]
enum ExpressionString {
    Val(Expression),
    Oper(Operation),
}

impl ExpressionString {
    fn to_val(self) -> anyhow::Result<Expression> {
        if let ExpressionString::Val(p) = self {
            return Ok(p);
        } else {
            anyhow::bail!("ExpressionString was not val it was: {self:?}")
        }
    }
}

fn handle_expression_prefix<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Operation> {
    assert_eq!(
        pair.as_rule(),
        Rule::expression_prefix,
        "a non Rule::expression reached handle_expression: {:?}",
        pair.as_rule()
    );
    let inner = pair.into_inner().next().unwrap();
    match inner.as_rule() {
        Rule::unary_operator_prefix => match inner.as_str() {
            "&" => Ok(Operation::Unary(UnaryOperator::Ref)),
            _ => unreachable!(),
        },

        _ => unreachable!(),
    }
}

pub fn handle_expression<'a>(pair: Pair<'a, Rule>) -> anyhow::Result<Expression> {
    assert_eq!(
        pair.as_rule(),
        Rule::expression,
        "a non Rule::expression reached handle_expression: {:?}",
        pair.as_rule()
    );
    let mut inner = pair.clone().into_inner();
    let mut e_string = Vec::new();
    while let Some(next) = inner.peek() {
        if next.as_rule() != Rule::expression_prefix {
            break;
        }

        e_string.push(ExpressionString::Oper(handle_expression_prefix(
            inner.next().unwrap(),
        )?));
    }

    let next = inner.next().unwrap();
    let exp = match next.as_rule() {
        Rule::expression_priority => {
            let mut expr = next.into_inner();
            handle_expression(expr.next().unwrap())?
        }
        Rule::literal_expression => {
            let literal = next.into_inner().next().unwrap();
            match literal.as_rule() {
                Rule::number => {
                    let literal = Literal::integer(literal.as_str(), None, None);
                    Expression::literal(literal)
                }
                Rule::string => {
                    let literal = Literal::string(unescape_string_literal(literal.as_str()));
                    Expression::literal(literal)
                }
                Rule::nullptr => Expression::literal(Literal::nullptr()),
                _ => unreachable!(""),
            }
        }
        Rule::path => Expression::identifier(handle_qualified_name(next)?),
        Rule::intrinsic_expression => handle_intrinsic_expression(next)?,
        Rule::block_expression => Expression::block(handle_block_expression(next)?),
        Rule::loop_expression => handle_loop_expression(next)?.into(),
        Rule::if_expression => Expression::if_(handle_if_expression(next)?),
        Rule::while_expression => {
            let mut inner = next.into_inner();
            let condition = handle_expression(inner.next().unwrap())?;
            let block = Expression::block(handle_block_expression(inner.next().unwrap())?);

            Expression::while_(WhileLoop::new(condition, block))
        }
        Rule::struct_expression => {
            let mut s = StructInit::default();
            let mut inner = next.into_inner();
            s.ident = handle_qualified_name(inner.next().unwrap())?;

            for i in inner {
                let mut named_field = i.into_inner();
                let ident = named_field.next().unwrap().as_str().to_string();
                let exp = handle_expression(named_field.next().unwrap())?;

                s.params.push((ident, exp));
            }

            return Ok(Expression::new(ExpressionKind::StructInit(s)));
        }
        un => unreachable!("\"{}\": {un:?}", pair.as_str()),
    };

    let mut postfix_rules = Vec::new();

    while let Some(postfix) = inner.next() {
        assert_eq!(postfix.as_rule(), Rule::expression_postfix, "non postfix");
        let postfix = postfix.into_inner().next().unwrap();
        match postfix.as_rule() {
            Rule::call_postfix => {}
            Rule::assignment_expression_postfix => {}
            Rule::binary_expression_postfix => {}
            Rule::unary_expression_postfix => {}
            Rule::member_access_postfix => {}
            Rule::index_access_postfix => {}
            Rule::method_call_postfix => {}
            Rule::casting_postfix => {}

            un => unreachable!("{un:?}"),
        }
        postfix_rules.push(postfix);
    }

    e_string.push(ExpressionString::Val(exp));
    for p in postfix_rules {
        match p.as_rule() {
            Rule::binary_expression_postfix => {
                let (operator, postfix) = handle_binary_expression_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Binary(operator)));
                e_string.push(ExpressionString::Val(postfix));
            }
            Rule::unary_expression_postfix => {
                let operator = handle_unary_expression_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Unary(operator)))
            }
            Rule::call_postfix => {
                let params = handle_call_expression_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Call(params)));
            }
            Rule::member_access_postfix => {
                let ident = handle_member_access_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Access(ident)));
            }
            Rule::assignment_expression_postfix => {
                let mut ex = p.into_inner();
                e_string.push(ExpressionString::Oper(Operation::Assign(
                    handle_expression(ex.next().unwrap())?,
                )));
            }
            Rule::index_access_postfix => {
                let ex = handle_index_access_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Index(ex)));
            }
            Rule::method_call_postfix => {
                let (ident, params) = handle_method_call_postfix(p)?;
                e_string.push(ExpressionString::Oper(Operation::Method(ident, params)));
            }
            // TODO: casting postfix was not thought through
            Rule::casting_postfix => {
                let ty = handle_type_expression(p.into_inner().next().unwrap())?;
                e_string.push(ExpressionString::Oper(Operation::Casting(ty)));
            }
            un => todo!("{un:?}:'{}'", p.as_str()),
        }
    }

    let mut out_q: Vec<ExpressionString> = Vec::new();
    let mut op_st = Vec::new();

    // reverse polish notatate
    for e in e_string {
        match e {
            ExpressionString::Val(v) => {
                out_q.push(ExpressionString::Val(v));
            }
            ExpressionString::Oper(o) => {
                if op_st.len() != 0 {
                    while let Some(lst) = op_st.last() {
                        if *lst >= o {
                            let lst = op_st.pop().unwrap();
                            out_q.push(ExpressionString::Oper(lst));
                        } else {
                            break;
                        }
                    }
                    op_st.push(o);
                } else {
                    op_st.push(o);
                }
            }
        }
    }
    for lst in op_st.into_iter().rev() {
        out_q.push(ExpressionString::Oper(lst));
    }

    fn handle_collapse(
        o: Operation,
        out_q: &mut Vec<ExpressionString>,
    ) -> anyhow::Result<Expression> {
        let mut get_next_val = || -> anyhow::Result<Expression> {
            match out_q.pop().unwrap() {
                ExpressionString::Val(v) => Ok(v),
                ExpressionString::Oper(o) => handle_collapse(o, out_q),
            }
        };
        match o {
            Operation::Index(index) => {
                let a = get_next_val()?;
                return Ok(Expression::index_access(a, index));
            }
            Operation::Access(ident) => {
                let a = get_next_val()?;

                return Ok(Expression::member_access(a, ident));
            }
            Operation::Method(ident, params) => {
                let a = get_next_val()?;

                return Ok(Expression::method_call(a, ident, params));
            }
            Operation::Call(params) => {
                let a = get_next_val()?;
                return Ok(Expression::call(a, params));
            }
            Operation::Unary(o) => {
                let a = get_next_val()?;
                return Ok(Expression::unary_operation(o, a));
            }
            Operation::Casting(cast) => {
                let a = get_next_val()?;
                return Ok(Expression::casting_expression(a, cast));
            }
            Operation::Binary(o) => {
                let b = get_next_val()?;
                let a = get_next_val()?;

                return Ok(Expression::binary_operation(o, a, b));
            }
            Operation::Assign(b) => {
                let a = get_next_val()?;
                return Ok(Expression::assignment(a, b));
            }
        }
    }

    while out_q.len() > 1 {
        if let ExpressionString::Oper(o) = out_q.pop().unwrap() {
            let e = handle_collapse(o, &mut out_q)?;
            out_q.push(ExpressionString::Val(e));
        }
    }

    return out_q.pop().unwrap().to_val();
}
