use super::{expressions::block::Block, *};
use crate::general::types::{
    templates::{TemplateRes, TemplateSpec},
    typeid::*,
};

#[derive(Debug, PartialEq)]
pub struct FunctionBuilder {
    pub ident: String,
    pub template: TemplateRes,
    pub specialization: TemplateSpec,
    pub ret_ty: Option<TypeID>,
    pub params: Vec<(Option<String>, TypeID)>,
    pub varidic: bool,
    pub constant: bool,
    pub body: Option<Block>,
    pub visibility: Visibility,
    pub attributes: Vec<Attribute>,
}

impl FunctionBuilder {
    pub fn new<S: AsRef<str>>(ident: S) -> Self {
        Self {
            visibility: Visibility::Private,
            constant: false,
            ident: ident.as_ref().to_string(),
            ret_ty: None,
            params: Vec::new(),
            varidic: false,
            body: None,
            template: TemplateRes::default(),
            specialization: TemplateSpec::default(),
            attributes: Vec::new(),
        }
    }

    pub fn set_body(mut self, body: Block) -> Self {
        self.body = Some(body);
        return self;
    }

    pub fn set_ret_ty<Ty: Into<TypeID>>(mut self, ty: Ty) -> Self {
        self.ret_ty = Some(ty.into());
        return self;
    }

    pub fn set_constant(mut self) -> Self {
        self.constant = true;
        return self;
    }

    pub fn set_varidic(mut self, varidic: bool) -> Self {
        self.varidic = varidic;
        return self;
    }

    pub fn varidic(mut self) -> Self {
        self.varidic = true;
        return self;
    }

    pub fn add_param<S: Into<String>, ITy: Into<TypeID>>(mut self, ident: S, ty: ITy) -> Self {
        let ident = ident.into();
        self.params.push((Some(ident), ty.into()));
        return self;
    }

    pub fn add_anon_param<ITy: Into<TypeID>>(mut self, ty: ITy) -> Self {
        self.params.push((None, ty.into()));

        return self;
    }

    pub fn set_restriction(mut self, res: TemplateRes) -> Self {
        self.template = res;
        return self;
    }

    pub fn add_attribute(mut self, attribute: Attribute) -> Self {
        self.attributes.push(attribute);
        self
    }

    pub fn build_c_function(self) -> Definition {
        let fun_c = FunctionC {
            attributes: self.attributes,
            varidic: self.varidic,
            return_ty: self.ret_ty,
            constant: self.constant,
            parameters: self.params,
        };
        return Definition {
            kind: DefinitionKind::FunctionC(fun_c),
            visibility: Visibility::Public,
            name: self.ident.into(),
            source: Default::default(),
        };
    }

    pub fn build_dec(self) -> Definition {
        assert!(self.body.is_none());
        let f = FunctionDeclaration {
            attributes: self.attributes,
            constant: self.constant,
            varidic: self.varidic,
            parameters: self
                .params
                .into_iter()
                .map(|(n, t)| (n.unwrap(), t))
                .collect(),
            return_ty: self.ret_ty,
            template: self.template,
        };
        return Definition {
            kind: DefinitionKind::FunctionDeclaration(f),
            visibility: self.visibility,
            name: self.ident.into(),
            source: Default::default(),
        };
    }

    pub fn build_def(self) -> Definition {
        assert!(self.body.is_some());
        let body = self.body.unwrap();
        let f = FunctionDefinition {
            body,
            decl: FunctionDeclaration {
                attributes: self.attributes,
                constant: self.constant,
                varidic: self.varidic,
                parameters: self
                    .params
                    .into_iter()
                    .map(|(n, t)| (n.unwrap(), t))
                    .collect(),
                return_ty: self.ret_ty,
                template: self.template,
            },
            specialization: self.specialization,
        };

        return Definition {
            kind: DefinitionKind::FunctionDefinition(f),
            visibility: self.visibility,
            name: self.ident.into(),
            source: Default::default(),
        };
    }
}

// since it lives in the AST the types are not yet resolved and are treated as paths
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDefinition {
    pub specialization: TemplateSpec,
    pub decl: FunctionDeclaration,
    pub body: Block,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    pub attributes: Vec<Attribute>,
    pub constant: bool,
    pub varidic: bool,
    pub return_ty: Option<TypeID>,
    pub parameters: Vec<(String, TypeID)>,
    pub template: TemplateRes,
}

impl FunctionDeclaration {
    pub fn into_type(&self) -> TypeID {
        TypeID::function(
            self.parameters.clone(),
            self.return_ty.clone().unwrap_or(TypeID::void()),
            self.varidic,
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionC {
    pub attributes: Vec<Attribute>,
    pub varidic: bool,
    pub constant: bool,
    pub return_ty: Option<TypeID>,
    pub parameters: Vec<(Option<String>, TypeID)>,
}

impl FunctionC {
    pub fn into_type(&self) -> TypeID {
        TypeID::function(
            self.parameters.clone(),
            self.return_ty.clone().unwrap_or(TypeID::void()),
            self.varidic,
        )
    }
}
