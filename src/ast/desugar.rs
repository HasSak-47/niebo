use crate::ast::{
    expressions::{block::Block, ExpressionKind},
    module::Module,
    project::Project,
    statements::{Statement, StatementKind},
    Definition, DefinitionKind, Expression,
};

/// Lowers surface syntax that the validator should never need to understand.
pub fn project(project: &mut Project) {
    module(&mut project.root_module);
    for dependency in project.external_projects.values_mut() {
        project_module(dependency);
    }
}

fn project_module(project: &mut Project) {
    module(&mut project.root_module);
    for dependency in project.external_projects.values_mut() {
        project_module(dependency);
    }
}

fn module(module: &mut Module) {
    for definition in &mut module.definitions {
        definition_(definition);
    }
    for implementation in &mut module.impls {
        for definition in &mut implementation.definitions {
            definition_(definition);
        }
    }
    for implementation in &mut module.trait_impls {
        for definition in &mut implementation.definitions {
            definition_(definition);
        }
    }
}

fn definition_(definition: &mut Definition) {
    match &mut definition.kind {
        DefinitionKind::Variable(variable) | DefinitionKind::VarC(variable) => {
            expression(&mut variable.value)
        }
        DefinitionKind::FunctionDefinition(function) => block(&mut function.body),
        DefinitionKind::Module(child) => module(child),
        DefinitionKind::Implementation(implementation) => {
            for definition in &mut implementation.definitions {
                definition_(definition);
            }
        }
        DefinitionKind::TraitImplementation(implementation) => {
            for definition in &mut implementation.definitions {
                definition_(definition);
            }
        }
        _ => {}
    }
}

fn block(block: &mut Block) {
    for statement in &mut block.statements {
        statement_(statement);
    }
}

fn statement_(statement: &mut Statement) {
    match &mut statement.kind {
        StatementKind::Definition(definition) => definition_(definition),
        StatementKind::Expression(expression)
        | StatementKind::Return(Some(expression))
        | StatementKind::Value(Some(expression)) => self::expression(expression),
        _ => {}
    }
}

fn expression(expression: &mut Expression) {
    match &mut *expression.kind {
        ExpressionKind::MethodCall(call) => {
            self::expression(&mut call.object);
            call.params.iter_mut().for_each(self::expression);
        }
        ExpressionKind::MemberAccess(access) => self::expression(&mut access.object),
        ExpressionKind::StructInit(init) => {
            for (_, value) in &mut init.params {
                self::expression(value);
            }
        }
        ExpressionKind::Block(block) => self::block(block),
        ExpressionKind::If(conditional) => {
            self::expression(&mut conditional.condition);
            self::expression(&mut conditional.then);
            if let Some(else_) = &mut conditional.else_ {
                self::expression(else_);
            }
        }
        ExpressionKind::Loop(loop_) => self::expression(&mut loop_.body),
        ExpressionKind::While(while_) => {
            self::expression(&mut while_.condition);
            self::expression(&mut while_.then);
        }
        ExpressionKind::Intrinsic(intrinsic) => {
            intrinsic.parameters.iter_mut().for_each(self::expression)
        }
        ExpressionKind::BinaryOperation(operation) => {
            operation.operands.iter_mut().for_each(self::expression)
        }
        ExpressionKind::UnaryOperation(operation) => self::expression(&mut operation.operand),
        ExpressionKind::Reference(reference) => self::expression(&mut reference.operand),
        ExpressionKind::Call(call) => {
            self::expression(&mut call.called);
            call.parameters.iter_mut().for_each(self::expression);
        }
        ExpressionKind::TraitCall(call) => {
            call.params.iter_mut().for_each(self::expression);
        }
        ExpressionKind::Assignment(place, value) => {
            self::expression(place);
            self::expression(value);
        }
        ExpressionKind::Casting(value, _) => self::expression(value),
        _ => {}
    }

    if let ExpressionKind::UnaryOperation(operation) = &*expression.kind {
        use crate::ast::expressions::operations::UnaryOperator;
        let mutable = match operation.operator {
            UnaryOperator::Ref => Some(false),
            UnaryOperator::MutableRef => Some(true),
            _ => None,
        };
        if let Some(mutable) = mutable {
            let source = expression.source.clone();
            *expression =
                Expression::reference(operation.operand.clone(), mutable).with_source(source);
            return;
        }
    }

    if let ExpressionKind::Call(call) = &*expression.kind {
        if let ExpressionKind::Identifier(path) = &*call.called.kind {
            if path.len() >= 2 {
                let mut owner = path.clone();
                let member = owner.v.pop().unwrap();
                let owner = crate::general::types::typeid::TypeID::named(owner);
                let called = Expression::associated(
                    owner,
                    crate::general::naming::QualifiedName { v: vec![member] },
                );
                let source = expression.source.clone();
                *expression = Expression::call(called, call.parameters.clone()).with_source(source);
                return;
            }
        }
    }

    if matches!(
        &*expression.kind,
        ExpressionKind::While(_)
            | ExpressionKind::BinaryOperation(_)
            | ExpressionKind::UnaryOperation(_)
    ) {
        let source = expression.source.clone();
        *expression = expression.simple_desugar().with_source(source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::expressions::{
        intrinsic::IntrinsicKind,
        loops::WhileLoop,
        operations::{BinaryOperator, UnaryOperator},
        ExpressionKind,
    };

    #[test]
    fn recursively_lowers_operations_to_calls() {
        let mut expression = Expression::binary_operation(
            BinaryOperator::Addition,
            Expression::literal("1"),
            Expression::binary_operation(
                BinaryOperator::Multiplication,
                Expression::literal("2"),
                Expression::literal("3"),
            ),
        );

        super::expression(&mut expression);

        let ExpressionKind::TraitCall(call) = &*expression.kind else {
            panic!()
        };
        assert_eq!(call.trait_name.to_string(), "core::traits::Add");
        assert_eq!(call.method, "add");
        assert!(matches!(
            &*call.params[1].kind,
            ExpressionKind::TraitCall(_)
        ));
    }

    #[test]
    fn lowers_index_to_dereferenced_index_call() {
        let mut expression = Expression::binary_operation(
            BinaryOperator::Index,
            Expression::identifier("items"),
            Expression::literal("0"),
        );

        super::expression(&mut expression);

        let ExpressionKind::Intrinsic(deref) = &*expression.kind else {
            panic!()
        };
        assert_eq!(deref.kind, IntrinsicKind::Deref);
        assert_eq!(deref.parameters.len(), 1);
        let ExpressionKind::TraitCall(deref_call) = &*deref.parameters[0].kind else {
            panic!()
        };
        assert_eq!(deref_call.trait_name.to_string(), "core::traits::Deref");
        assert_eq!(deref_call.method, "deref");
        assert_eq!(deref_call.params.len(), 1);
        let ExpressionKind::TraitCall(call) = &*deref_call.params[0].kind else {
            panic!()
        };
        assert_eq!(call.trait_name.to_string(), "core::traits::Index");
        assert_eq!(call.method, "index");
        assert_eq!(call.params.len(), 2);
    }

    #[test]
    fn lowers_qualified_calls_to_associated_calls() {
        let mut expression = Expression::call(
            Expression::identifier("foo::Foo::bar"),
            vec![Expression::identifier("a"), Expression::identifier("b")],
        );

        super::expression(&mut expression);

        let ExpressionKind::Call(call) = &*expression.kind else {
            panic!()
        };
        let ExpressionKind::Associated(owner, member) = &*call.called.kind else {
            panic!()
        };
        let crate::general::types::typeid::TypeIDKind::Named(owner) = &owner.kind else {
            panic!()
        };
        assert_eq!(owner.to_string(), "foo::Foo");
        assert_eq!(member.to_string(), "bar");
        assert_eq!(call.parameters.len(), 2);
    }

    #[test]
    fn lowers_references_to_builtin_reference_expressions() {
        for (operator, expected_mutable) in [
            (UnaryOperator::Ref, false),
            (UnaryOperator::MutableRef, true),
        ] {
            let mut expression =
                Expression::unary_operation(operator, Expression::identifier("value"));

            super::expression(&mut expression);

            let ExpressionKind::Reference(reference) = &*expression.kind else {
                panic!()
            };
            assert_eq!(reference.mutable, expected_mutable);
        }
    }

    #[test]
    fn lowers_while_to_loop_with_a_break_branch() {
        let mut expression = Expression::while_(WhileLoop::new(
            Expression::literal("1"),
            Expression::block(Block::new()),
        ));

        super::expression(&mut expression);

        let ExpressionKind::Loop(loop_) = &*expression.kind else {
            panic!()
        };
        let ExpressionKind::Block(body) = &*loop_.body.kind else {
            panic!()
        };
        let StatementKind::Expression(header) = &body.statements[0].kind else {
            panic!()
        };
        let ExpressionKind::If(header) = &*header.kind else {
            panic!()
        };
        let ExpressionKind::Block(break_block) = &*header.else_.as_ref().unwrap().kind else {
            panic!()
        };
        assert!(matches!(
            break_block.statements[0].kind,
            StatementKind::Break(_)
        ));
    }
}
