pub mod templates;
pub mod typeid;
pub mod typeshape;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IntegerPrecision {
    Bit(usize),
    Size,
}
