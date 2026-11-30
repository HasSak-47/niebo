use crate::general::types::templates::TemplateRes;

use super::*;
use std::collections::HashMap;

pub struct TraitBuilder {
    ident: String,
    visibility: Visibility,
    functions: HashMap<String, FunctionDeclaration>,
    associated_types: HashMap<String, AssociatedTypeDeclaration>,
    template: TemplateRes,
}

impl TraitBuilder {
    pub fn new<S: Into<String>>(ident: S) -> Self {
        let ident = ident.into();
        return Self {
            ident,
            template: TemplateRes::default(),
            visibility: Visibility::Private,
            functions: HashMap::new(),
            associated_types: HashMap::new(),
        };
    }

    pub fn add_function_declaration(mut self, name: String, function: FunctionDeclaration) -> Self {
        self.functions.insert(name, function);
        self
    }

    pub fn add_associated_type(mut self, name: String) -> Self {
        self.associated_types
            .insert(name, AssociatedTypeDeclaration { default: None });
        self
    }

    pub fn add_associated_type_default(mut self, name: String, default: TypeID) -> Self {
        self.associated_types.insert(
            name,
            AssociatedTypeDeclaration {
                default: Some(default),
            },
        );
        self
    }

    pub fn set_template(mut self, template: TemplateRes) -> Self {
        self.template = template;
        return self;
    }

    pub fn build_def(self) -> Definition {
        Definition {
            kind: DefinitionKind::Trait(Trait {
                functions: self.functions,
                associated_types: self.associated_types,
                template: self.template,
            }),
            visibility: self.visibility,
            name: self.ident.into(),
            source: Default::default(),
        }
    }
}

/**
 * simple trait definition
```niebo
inter Foo {
    // allowed
    fn bar(...) -> TypeBar;
    fn baz(...) -> TypeBaz;
    ...
    // disallowed
    // shit to annoying to handle
    fn foo(...) -> TypeFoo {
        ...
    }
```
}

 */
#[derive(Debug, Clone, PartialEq)]
pub struct AssociatedTypeDeclaration {
    pub default: Option<TypeID>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trait {
    pub functions: HashMap<String, FunctionDeclaration>,
    pub associated_types: HashMap<String, AssociatedTypeDeclaration>,
    pub template: TemplateRes,
}
