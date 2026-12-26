use oxc::{
    ast::ast::{AssignmentTarget, CallExpression, Expression, Statement},
    span::{GetSpan, Span},
};

use crate::project::{FileId, Project, Resolved};

pub fn effects(project: &Project<'_>, file: FileId, known: &[Span]) -> Vec<Span> {
    let effects = Effects { project, file };
    let statements = project.files[file].program.body.iter();
    statements
        .filter(|statement| effects.has_one(statement))
        .map(GetSpan::span)
        .filter(|span| !known.iter().any(|own| span.contains_inclusive(*own)))
        .collect()
}

struct Effects<'p, 'a> {
    project: &'p Project<'a>,
    file: FileId,
}

impl<'a> Effects<'_, 'a> {
    fn has_one(&self, statement: &Statement<'a>) -> bool {
        match statement {
            Statement::ExpressionStatement(own) => self.is_effect(&own.expression),
            Statement::BlockStatement(own) => self.any(&own.body),
            Statement::ForInStatement(own) => self.has_one(&own.body),
            Statement::ForOfStatement(own) => self.has_one(&own.body),
            Statement::ForStatement(own) => self.has_one(&own.body),
            Statement::IfStatement(own) => {
                let no = own.alternate.as_ref();
                self.has_one(&own.consequent) || no.is_some_and(|own| self.has_one(own))
            }
            Statement::ThrowStatement(_) => true,
            Statement::TryStatement(own) => self.any(&own.block.body),
            _ => false,
        }
    }

    fn any(&self, statements: &[Statement<'a>]) -> bool {
        statements.iter().any(|statement| self.has_one(statement))
    }

    fn is_effect(&self, expression: &Expression<'a>) -> bool {
        match expression.get_inner_expression() {
            Expression::AssignmentExpression(own) => match &own.left {
                AssignmentTarget::ComputedMemberExpression(place) => self.is_outside(&place.object),
                AssignmentTarget::StaticMemberExpression(place) => self.is_outside(&place.object),
                _ => false,
            },
            Expression::AwaitExpression(own) => self.is_effect(&own.argument),
            Expression::CallExpression(own) => self.is_lasting(own),
            Expression::LogicalExpression(own) => self.is_effect(&own.right),
            Expression::NewExpression(_) => true,
            Expression::UnaryExpression(own) => self.is_effect(&own.argument),
            _ => false,
        }
    }

    fn is_lasting(&self, call: &CallExpression<'a>) -> bool {
        let Some(place) = call.callee.get_inner_expression().as_member_expression() else {
            return self.package_of(&call.callee) != Some("dotenv".into());
        };
        match place.object().get_inner_expression() {
            Expression::CallExpression(own) => self.is_lasting(own),
            object => {
                let first = call.arguments.first().and_then(|own| own.as_expression());
                let is_named = |name: &str| object.is_specific_id(name);
                let is_object = is_named("Object") || is_named("Reflect");
                match first.filter(|_| is_object) {
                    Some(first) => self.is_outside(first),
                    None => !is_named("console") && self.is_outside(object),
                }
            }
        }
    }

    fn is_outside(&self, object: &Expression<'a>) -> bool {
        let mut root = object.get_inner_expression();
        while let Some(member) = root.as_member_expression() {
            root = member.object().get_inner_expression();
        }
        let Expression::Identifier(name) = root else {
            return true;
        };
        let scoping = self.project.files[self.file].semantic.scoping();
        let symbol = scoping.get_reference(name.reference_id()).symbol_id();
        match symbol.map(|symbol| self.project.resolve(self.file, symbol)) {
            Some(Resolved::Package(package, _)) => package != "dotenv",
            Some(_) => false,
            None => true,
        }
    }

    fn package_of(&self, callee: &Expression<'a>) -> Option<String> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        let scoping = self.project.files[self.file].semantic.scoping();
        let symbol = scoping.get_reference(name.reference_id()).symbol_id()?;
        match self.project.resolve(self.file, symbol) {
            Resolved::Package(package, _) => Some(package),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use oxc::allocator::Allocator;

    use super::*;

    #[test]
    fn work_at_the_top_of_a_file_is_found() {
        let source = "import * as Sentry from '@sentry/node'
import dotenv from 'dotenv'
import { extend } from './other'

const names = new Set<string>()
const labels: Record<string, string> = {}
const start = async () => {}

dotenv.config()
names.add('a')
labels.a = 'b'
Object.assign(labels, { b: 'c' })
if (names.size) labels.c = 'd'
console.log('ready')
Sentry.init({ dsn: 'a' })
process.on('SIGTERM', () => process.exit(0))
process.env.TZ = 'UTC'
if (!process.env.SECRET) {
  throw new Error('no secret')
}
start().catch(console.error)
extend(names)
setInterval(() => names.clear(), 1000).unref()
";
        let folder = std::env::temp_dir().join(format!("cargohold-effects-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("config.ts");
        fs::write(&path, source).unwrap();
        fs::write(folder.join("other.ts"), "export const extend = () => {}").unwrap();
        let allocator = Allocator::default();
        let project = Project::load(&allocator, &folder, std::slice::from_ref(&path));
        fs::remove_dir_all(&folder).unwrap();
        let project = project.unwrap();
        let file = project.file(&path).unwrap();
        let first_words = |known: &[Span]| -> Vec<&str> {
            let found = effects(&project, file, known);
            found
                .iter()
                .map(|span| span.source_text(source).split('(').next().unwrap())
                .collect()
        };
        let expected = [
            "Sentry.init",
            "process.on",
            "process.env.TZ = 'UTC'",
            "if ",
            "start",
            "extend",
            "setInterval",
        ];
        assert_eq!(first_words(&[]), expected);
        let at = source.find("() => names.clear").unwrap() as u32;
        assert_eq!(first_words(&[Span::new(at, at + 5)]), expected[..6]);
    }
}
