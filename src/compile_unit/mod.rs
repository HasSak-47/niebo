use crate::{
    ast::{
        Definition, DefinitionKind,
        expressions::{Expression, ExpressionKind},
        project::Project,
        statements::{Statement, StatementKind},
    },
    general::{naming::QualifiedName, source_formatter::SourceFormatter},
    ir::generator::IRGenerator,
    validation::{Scope, ty_registry::TypeRegistry},
};

impl IRGenerator {
    fn ex_pass(&mut self, ex: &mut Expression) -> anyhow::Result<()> {
        match ex.kind.as_mut() {
            ExpressionKind::TraitCall(t) => {
                let ty_data = self.ty_registry.type_data(&t.self_);
                let tdata = ty_data.trait_data(&t.trait_name).unwrap();
                let method = tdata.methods.get(&t.method).unwrap();
                for attr in &method.attr {
                    if attr.name == QualifiedName::from("noop") {
                        assert!(t.params.len() == 1);
                        *ex = t.params[0].clone();
                        return Ok(());
                    }
                    if attr.name == QualifiedName::from("inline") {
                        assert!(t.params.len() == 1);
                        *ex = t.params[0].clone();
                        return Ok(());
                    }
                }
            }
            ExpressionKind::Intrinsic(intrinsic) => {
                for param in &mut intrinsic.parameters {
                    self.ex_pass(param)?;
                }
            }
            ExpressionKind::Loop(loop_) => {
                self.ex_pass(&mut loop_.body)?;
            }
            ExpressionKind::Block(block) => {
                for stmt in &mut block.statements {
                    self.stmt_pass(stmt)?;
                }
            }
            ExpressionKind::If(cond) => {
                self.ex_pass(&mut cond.condition)?;
                self.ex_pass(&mut cond.then)?;
                if let Some(s) = &mut cond.else_ {
                    self.ex_pass(s)?;
                }
            }
            ExpressionKind::Assignment(a, b) => {
                self.ex_pass(a)?;
                self.ex_pass(b)?;
            }
            ExpressionKind::MemberAccess(access) => {
                self.ex_pass(&mut access.object)?;
            }
            ExpressionKind::Identifier(ident) => {}
            ExpressionKind::Call(ident) => {}

            un => unreachable!("unreachable: {un:?}"),
        }

        return Ok(());
    }
    fn stmt_pass(&mut self, stmt: &mut Statement) -> anyhow::Result<()> {
        match &mut stmt.kind {
            StatementKind::Expression(exp) => {
                self.ex_pass(exp)?;
            }
            _ => {}
        }

        return Ok(());
    }
    fn def_pass(&mut self, def: &mut Definition) -> anyhow::Result<()> {
        match &mut def.kind {
            DefinitionKind::Module(md) => {
                for def in &mut md.definitions {
                    self.def_pass(def)?;
                }
            }

            DefinitionKind::FunctionDefinition(func) => {
                for stmt in &mut func.body.statements {
                    self.stmt_pass(stmt)?;
                }
            }
            _ => {}
        }

        return Ok(());
    }
    pub fn compiler_pass(&mut self) -> anyhow::Result<()> {
        let mut p = self.project.clone();
        for def in &mut p.root_module.definitions {
            self.def_pass(def)?;
        }
        self.project = p;
        return Ok(());
    }
}
