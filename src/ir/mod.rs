pub mod generator;

use crate::general::{naming::QualifiedName, types::typeid::TypeID};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ValueID(pub usize);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SlotID(pub usize);
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockID(pub usize);
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringID(pub usize);

// All the IR emitted for one compilation unit.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Module {
    pub declarations: Vec<FunctionDeclaration>,
    pub functions: Vec<Function>,
    pub strings: Vec<Vec<u8>>,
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
    pub params: Vec<Parameter>,
    pub slots: Vec<Slot>,
    pub blocks: Vec<BasicBlock>,
    pub entry: BlockID,
}

// Parameters are immutable values. Their IDs share the namespace used by
// instruction results within their function.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub id: ValueID,
    pub ty: TypeID,
}

// Mutable local storage. Reading and writing it requires `Load` and `Store`.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    pub id: SlotID,
    pub name: Option<String>,
    pub ty: TypeID,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BasicBlock {
    pub id: BlockID,
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    // Evaluate an operation and bind its result to an immutable value ID.
    Value {
        result: ValueID,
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
    Address(ValueID),
}

// Constants are operands and do not need their own instructions.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    ID(ValueID),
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
    Indirect(ValueID),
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
