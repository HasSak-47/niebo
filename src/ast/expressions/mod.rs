pub mod block;
pub mod call;
pub mod conditional;
pub mod init;
pub mod intrinsic;
pub mod literal;
pub mod loops;
pub mod member_access;
pub mod operations;
pub mod reference;

use std::fmt::Display;

use crate::{
    ast::{
        expressions::{
            block::Block,
            call::Call,
            conditional::Conditional,
            init::StructInit,
            intrinsic::{Intrinsic, IntrinsicKind},
            literal::Literal,
            loops::{LoopExpression, WhileLoop},
            member_access::{MemberAccess, MethodCall},
            operations::{BinaryOperation, BinaryOperator, UnaryOperation, UnaryOperator},
            reference::Reference,
        },
        SourceInfo,
    },
    general::{
        naming::{QualifiedName, QualifiedNameSegment},
        types::typeid::TypeID,
    },
};

#[derive(Debug, Clone, PartialEq)]
pub struct TraitCall {
    pub self_: TypeID,
    pub trait_name: QualifiedName,
    pub method: String,
    pub params: Vec<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionKind {
    MethodCall(MethodCall),
    MemberAccess(MemberAccess),
    StructInit(StructInit),
    Block(Block),
    If(Conditional),
    Loop(LoopExpression),
    While(WhileLoop),
    Literal(Literal),
    Identifier(QualifiedName),
    Intrinsic(Intrinsic),
    BinaryOperation(BinaryOperation),
    UnaryOperation(UnaryOperation),
    Reference(Reference),
    Call(Call),
    Assignment(Expression, Expression),
    Casting(Expression, TypeID),
    // like Foo::bar
    Associated(TypeID, QualifiedName),
    // like <Foo as Bar>::baz
    TraitCall(TraitCall),
}

impl Display for ExpressionKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExpressionKind::MethodCall(a) => write!(f, "{}", a),
            ExpressionKind::MemberAccess(a) => write!(f, "{}", a),
            ExpressionKind::Block(a) => write!(f, "{}", a),
            ExpressionKind::If(a) => write!(f, "{}", a),
            ExpressionKind::Loop(a) => write!(f, "{}", a),
            ExpressionKind::While(a) => write!(f, "{}", a),
            ExpressionKind::Literal(a) => write!(f, "{}", a),
            ExpressionKind::Identifier(a) => write!(f, "{}", a),
            ExpressionKind::Intrinsic(a) => write!(f, "{}", a),
            ExpressionKind::BinaryOperation(a) => write!(f, "{}", a),
            ExpressionKind::UnaryOperation(a) => write!(f, "{}", a),
            ExpressionKind::Reference(a) => write!(f, "{}", a),
            ExpressionKind::Call(a) => write!(f, "{}", a),
            ExpressionKind::Assignment(a, b) => write!(f, "({} = {})", a, b),
            ExpressionKind::StructInit(a) => write!(f, "{}", a),
            ExpressionKind::Casting(a, b) => write!(f, "({} as {})", a, b),
            ExpressionKind::Associated(a, b) => write!(f, "{}::{}", a, b),
            ExpressionKind::TraitCall(call) => write!(f, "{call}"),
        }
    }
}

impl Display for TraitCall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "<Self as {}>::{}(", self.trait_name, self.method)?;
        for (index, param) in self.params.iter().enumerate() {
            if index != 0 {
                write!(f, ", ")?;
            }
            write!(f, "{param}")?;
        }
        write!(f, ")")
    }
}

#[derive(Debug, Default, Clone)]
pub enum ValueKind {
    #[default]
    Value,
    Place,
}

#[derive(Debug, Clone)]
pub struct Expression {
    pub kind: Box<ExpressionKind>,
    pub ret_ty: Option<TypeID>,
    pub constant: bool,
    pub source: SourceInfo,
    pub val_kind: Option<ValueKind>,
}

impl PartialEq for Expression {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind && self.ret_ty == other.ret_ty && self.constant == other.constant
    }
}

impl Display for Expression {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.kind)
    }
}

impl Expression {
    pub fn assignment(var: Expression, value: Expression) -> Self {
        return Self {
            kind: Box::new(ExpressionKind::Assignment(var, value)),
            ret_ty: None,
            constant: false,
            source: Default::default(),
            val_kind: None,
        };
    }

    pub fn method_call<P: Into<QualifiedNameSegment>>(
        object: Expression,
        method: P,
        params: Vec<Expression>,
    ) -> Self {
        let method = method.into();

        return Expression {
            kind: Box::new(ExpressionKind::MethodCall(MethodCall {
                object,
                method,
                params,
            })),
            constant: true,
            ret_ty: None,
            source: Default::default(),
            val_kind: None,
        };
    }

    pub fn member_access<P: Into<QualifiedNameSegment>>(object: Expression, member: P) -> Self {
        let member = member.into();

        return Expression {
            kind: Box::new(ExpressionKind::MemberAccess(MemberAccess {
                object,
                member,
            })),
            constant: true,
            ret_ty: None,
            source: Default::default(),
            val_kind: Some(ValueKind::Place),
        };
    }

    pub fn from_literal(l: Literal) -> Self {
        return Expression {
            kind: Box::new(ExpressionKind::Literal(l)),
            ret_ty: None,
            constant: true,
            source: Default::default(),
            val_kind: None,
        };
    }
    pub fn new(kind: ExpressionKind) -> Self {
        Self {
            ret_ty: None,
            kind: Box::new(kind),
            constant: false,
            source: Default::default(),
            val_kind: None,
        }
    }

    pub fn with_source(mut self, source: crate::ast::SourceInfo) -> Self {
        self.source = source;
        self
    }

    pub fn block(block: Block) -> Self {
        Self::new(ExpressionKind::Block(block))
    }

    pub fn if_(conditional: Conditional) -> Self {
        Self::new(ExpressionKind::If(conditional))
    }

    pub fn loop_(body: Expression, label: Option<String>) -> Self {
        Self::new(ExpressionKind::Loop(LoopExpression { label, body }))
    }

    pub fn while_(while_loop: WhileLoop) -> Self {
        Self::new(ExpressionKind::While(while_loop))
    }

    pub fn literal<L: Into<Literal>>(literal: L) -> Self {
        let literal = literal.into();

        Self::new(ExpressionKind::Literal(literal))
    }

    pub fn identifier<P: Into<QualifiedName>>(path: P) -> Self {
        let path = path.into();
        let mut s = Self::new(ExpressionKind::Identifier(path));
        s.val_kind = Some(ValueKind::Place);
        return s;
    }

    pub fn intrinsic(kind: IntrinsicKind, parameters: Vec<Expression>) -> Self {
        Self::new(ExpressionKind::Intrinsic(Intrinsic::new(kind, parameters)))
    }

    pub fn binary_operation(operation: BinaryOperator, a: Expression, b: Expression) -> Self {
        Self::new(ExpressionKind::BinaryOperation(BinaryOperation {
            operator: operation,
            operands: [a, b],
        }))
    }

    pub fn unary_operation(operator: UnaryOperator, operand: Expression) -> Self {
        return Self::new(ExpressionKind::UnaryOperation(UnaryOperation {
            operator: operator,
            operand: operand,
        }));
    }

    pub fn reference(operand: Expression, mutable: bool) -> Self {
        Self::new(ExpressionKind::Reference(Reference { operand, mutable }))
    }

    pub fn call(called: Expression, params: Vec<Expression>) -> Self {
        Self::new(ExpressionKind::Call(Call::new(called, params)))
    }

    pub fn trait_call(
        self_: TypeID,
        trait_name: QualifiedName,
        method: String,
        params: Vec<Expression>,
    ) -> Self {
        Self::new(ExpressionKind::TraitCall(TraitCall {
            self_,
            trait_name,
            method,
            params,
        }))
    }

    pub fn associated(owner: TypeID, member: QualifiedName) -> Self {
        Self::new(ExpressionKind::Associated(owner, member))
    }

    pub fn simple_desugar(&self) -> Self {
        return match &*self.kind {
            ExpressionKind::While(w) => w.simple_desugar(),
            ExpressionKind::BinaryOperation(b) => b.simple_desugar(),
            ExpressionKind::UnaryOperation(u) => u.simple_desugar(),
            _ => self.clone(),
        };
    }

    pub fn casting_expression(exp: Expression, ty: TypeID) -> Self {
        return Self::new(ExpressionKind::Casting(exp, ty));
    }
}
