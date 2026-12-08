pub mod formatter;
pub mod generator;
pub mod lowerer;

use std::fmt::Display;

use crate::general::{naming::QualifiedName, types::typeid::TypeID};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlotID(pub usize);
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockID(pub usize);
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringID(pub usize);

impl Display for SlotID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Display for BlockID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Display for StringID {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

// All the IR emitted for one compilation unit.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Module {
    pub declarations: Vec<FunctionDeclaration>,
    pub functions: Vec<Function>,
    pub strings: Vec<Vec<u8>>,
}

impl Display for Module {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::general::source_formatter::SourceFormatter::fmt_source(self, f, 0)
    }
}

// A function signature, whether defined here or supplied externally.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    pub name: QualifiedName,
    pub params: Vec<TypeID>,
    pub return_type: TypeID,
    pub variadic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub decl: FunctionDeclaration,
    /// Slots initialized by the caller, in declaration order.
    pub params: Vec<SlotID>,
    pub slots: Vec<Slot>,
    /// Source-level variables retained for diagnostics and debug information.
    pub variables: Vec<SourceVariable>,
    pub blocks: Vec<BasicBlock>,
    pub entry: BlockID,
}

// Mutable storage for parameters, locals, and temporary expression results.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub id: SlotID,
    pub name: Option<String>,
    pub ty: TypeID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SourceVariable {
    pub name: String,
    pub slot: SlotID,
    pub ty: TypeID,
    pub mutable: bool,
    pub declared_in: BlockID,
    pub parameter: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BasicBlock {
    pub id: BlockID,
    /// Original label when one exists, otherwise a descriptive generated name.
    pub name: Option<String>,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    // Evaluate an operation and write its result to mutable storage.
    Assign {
        destination: SlotID,
        ty: TypeID,
        operation: ValueKind,
    },
    // Write a value into mutable storage.
    Store {
        destination: Place,
        value: Value,
    },
}

// Value-producing operations. None change control flow, although calls can
// still have externally visible side effects.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueKind {
    Load(Place),
    AddressOf(Place),
    Call {
        target: CallTarget,
        arguments: Vec<Value>,
    },
    Cast {
        value: Value,
        target: TypeID,
    },
    FieldAddress {
        base: Place,
        field: usize,
    },
    IndexAddress {
        base: Place,
        index: Value,
    },
    Aggregate {
        ty: TypeID,
        members: Vec<Value>,
    },
}

// A writable location, as opposed to the value stored there.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Slot(SlotID),
    // A value containing an address, such as the result of `FieldAddress`.
    Address(SlotID),
}

// Constants are operands and do not need their own instructions.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Slot(SlotID),
    Integer {
        positive: bool,
        value: u128,
        ty: TypeID,
    },
    Float {
        value: f64,
        ty: TypeID,
    },
    Bool(bool),
    Null(TypeID),
    String(StringID),
    Function(QualifiedName),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CallTarget {
    Direct(QualifiedName),
    Indirect(SlotID),
    Intrinsic(Intrinsic),
}

// Compiler-defined operations which may become LLVM instructions or runtime
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Intrinsic {
    PrimitiveCoercion(TypeID),
    PointerCast(TypeID),
    Copy,
    IndexPointer,
    Negate,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    LessThan,
    LessThanOrEqual,
    GreaterThan,
    GreaterThanOrEqual,
}

/// Every basic block ends in exactly one terminator.
#[derive(Debug, Clone, PartialEq)]
pub enum Terminator {
    Jump(BlockID),
    Branch {
        condition: Value,
        then_block: BlockID,
        else_block: BlockID,
    },
    Return(Option<Value>),
    Unreachable,
}
