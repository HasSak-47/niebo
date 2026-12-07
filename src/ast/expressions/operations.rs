use std::fmt::Display;

use crate::{
    ast::expressions::intrinsic::IntrinsicKind,
    general::{naming::QualifiedName, types::typeid::TypeID},
};

use super::Expression;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum BinaryOperator {
    // bitwise operations
    // IntT o IntT -> IntT
    BitShitLeft,
    BitShitRight,
    BitwiseOr,
    BitwiseAnd,
    BitwiseXor,

    // arithmetic operations
    // T o T -> T
    Addition,
    Multiplication,
    Substraction,
    Division,
    Module,

    // boolean operations
    // T o T -> bool
    Greater,
    Lesser,
    GreaterOrEqual,
    LesserOrEqual,
    Equal,
    NotEqual,

    // Misc
    Index,
}

impl Display for BinaryOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BinaryOperator::BitShitLeft => write!(f, ">>"),
            BinaryOperator::BitShitRight => write!(f, "<<"),
            BinaryOperator::BitwiseOr => write!(f, "|"),
            BinaryOperator::BitwiseAnd => write!(f, "&"),
            BinaryOperator::BitwiseXor => write!(f, "^"),
            BinaryOperator::Addition => write!(f, "+"),
            BinaryOperator::Multiplication => write!(f, "*"),
            BinaryOperator::Substraction => write!(f, "-"),
            BinaryOperator::Division => write!(f, "/"),
            BinaryOperator::Module => write!(f, "%"),
            BinaryOperator::Greater => write!(f, ">"),
            BinaryOperator::Lesser => write!(f, "<"),
            BinaryOperator::GreaterOrEqual => write!(f, ">="),
            BinaryOperator::LesserOrEqual => write!(f, "<="),
            BinaryOperator::Equal => write!(f, "=="),
            BinaryOperator::NotEqual => write!(f, "!="),
            BinaryOperator::Index => write!(f, "[]"),
        }
    }
}

impl BinaryOperator {
    pub fn into_operation_call(&self) -> QualifiedName {
        let (operation, method) = match self {
            BinaryOperator::Addition => ("Add", "add"),
            BinaryOperator::Substraction => ("Sub", "sub"),
            BinaryOperator::Multiplication => ("Mul", "mul"),
            BinaryOperator::Division => ("Div", "div"),
            BinaryOperator::Equal => ("Eq", "eq"),
            BinaryOperator::NotEqual => ("NEq", "neq"),
            BinaryOperator::LesserOrEqual => ("LEq", "leq"),
            BinaryOperator::GreaterOrEqual => ("GEq", "geq"),
            BinaryOperator::Lesser => ("Les", "les"),
            BinaryOperator::Greater => ("Gre", "gre"),
            BinaryOperator::Index => ("Index", "index"),
            _ => todo!(),
        };

        let mut path = QualifiedName::from("core::traits");
        path.add_segment(operation);
        path.add_segment(method);
        path
    }
}

// maybe I should add bitwise unary operations idk
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnaryOperator {
    // T o -> U
    Deref,
    // T o -> U
    Ref,
    MutableRef,
    // T o -> T
    Negation,
    Increase,
    Decrease,

    // T o  -> bool, O, R
    EarlyRet,

    // T o -> bool
    Not,
}

impl UnaryOperator {
    pub fn into_operation_call(&self) -> QualifiedName {
        let (operation, method) = match self {
            UnaryOperator::Negation => ("Neg", "neg"),
            UnaryOperator::Increase => ("Inc", "ing"),
            UnaryOperator::Decrease => ("Dec", "dec"),
            UnaryOperator::Deref => ("Deref", "deref"),
            td => todo!("{td:?}"),
        };

        let mut path = QualifiedName::from("core::traits");
        path.add_segment(operation);
        path.add_segment(method);
        path
    }
}

impl Display for UnaryOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Deref => write!(f, "*"),
            Self::Ref => write!(f, "&"),
            Self::MutableRef => write!(f, "&mut"),
            Self::Negation => write!(f, "-"),

            Self::Increase => write!(f, "--"),
            Self::Decrease => write!(f, "++"),
            Self::EarlyRet => write!(f, "?"),
            Self::Not => write!(f, "!"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnaryOperation {
    pub operator: UnaryOperator,
    pub operand: Expression,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BinaryOperation {
    pub operator: BinaryOperator,
    pub operands: [Expression; 2],
}

impl Display for UnaryOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({} {})", self.operand, self.operator)
    }
}

impl Display for BinaryOperation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.operator {
            BinaryOperator::Index => write!(f, "({}[{}])", self.operands[0], self.operands[1]),
            _ => write!(
                f,
                "({} {} {})",
                self.operands[0], self.operator, self.operands[1]
            ),
        }
    }
}

impl UnaryOperation {
    pub fn new(operator: UnaryOperator, operand: Expression) -> Self {
        Self { operator, operand }
    }

    pub fn simple_desugar(&self) -> Expression {
        let mut path = self.operator.into_operation_call();
        let method = path.v.pop().unwrap();
        let trait_call = Expression::trait_call(
            TypeID::self_(),
            path,
            method.ident,
            vec![self.operand.clone()],
        );
        if let UnaryOperator::Deref = self.operator {
            Expression::intrinsic(IntrinsicKind::Deref, vec![trait_call])
        } else {
            trait_call
        }
    }
}

impl BinaryOperation {
    pub fn new(operator: BinaryOperator, left: Expression, right: Expression) -> Self {
        Self {
            operator,
            operands: [left, right],
        }
    }

    pub fn simple_desugar(&self) -> Expression {
        let mut path = self.operator.into_operation_call();
        let method = path.v.pop().unwrap();
        let call = Expression::trait_call(
            TypeID::self_(),
            path,
            method.ident,
            vec![self.operands[0].clone(), self.operands[1].clone()],
        );

        if self.operator == BinaryOperator::Index {
            Expression::unary_operation(UnaryOperator::Deref, call).simple_desugar()
        } else {
            call
        }
    }
}
