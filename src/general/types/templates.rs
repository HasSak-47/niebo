use crate::general::{naming::QualifiedName, types::typeid::TypeID};

/**
A pair of Foo: Bar + Baz + ...
*/
#[derive(Debug, Default, PartialEq, Clone, Eq, Hash)]
pub struct Restriction {
    pub name: String,
    pub restrictions: Vec<QualifiedName>,
}

/**
A set of
    Foo1: Bar1 + Baz1 + ...
    Foo2: Bar2 + Baz2 + ...
    ...
*/
#[derive(Debug, Default, PartialEq, Clone, Eq, Hash)]
pub struct TemplateRes {
    pub restricted: Vec<Restriction>,
}

impl TemplateRes {
    pub fn no_restriction() -> Self {
        Self {
            restricted: Vec::new(),
        }
    }
    pub fn add_restriction(&mut self, name: String, restrictions: Vec<QualifiedName>) {
        self.restricted.push(Restriction { name, restrictions });
    }

    pub fn add_restriction_full(&mut self, res: Restriction) {
        self.restricted.push(res);
    }

    pub fn is_empty(&self) -> bool {
        return self.restricted.is_empty();
    }
}

/**
this thingy <i32, Foo, bar::Baz, ...>
*/
#[derive(Debug, Default, PartialEq, Clone)]
pub struct TemplateSpec {
    pub initialized: Vec<TypeID>,
}

impl TemplateSpec {
    pub fn add_specialization(&mut self, ty: TypeID) {
        self.initialized.push(ty);
    }
}
