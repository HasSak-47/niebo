use crate::general::{naming::QualifiedName, types::typeid::TypeID};

#[derive(Debug, Default, PartialEq, Clone)]
pub struct Restriction {
    pub name: String,
    pub restrictions: Vec<QualifiedName>,
}

#[derive(Debug, Default, PartialEq, Clone)]
pub struct TemplateRes {
    pub restricted: Vec<Restriction>,
}

impl TemplateRes {
    pub fn add_restriction(&mut self, name: String, restrictions: Vec<QualifiedName>) {
        self.restricted.push(Restriction { name, restrictions });
    }

    pub fn is_empty(&self) -> bool {
        return self.restricted.is_empty();
    }
}

#[derive(Debug, Default, PartialEq, Clone)]
pub struct TemplateSpec {
    pub initialized: Vec<(String, TypeID)>,
}

impl TemplateSpec {
    pub fn add_specialization(&mut self, name: String, ty: TypeID) {
        self.initialized.push((name, ty));
    }
}
