use oxc::{
    ast::{
        AstKind,
        ast::{
            BinaryExpression, BindingPattern, CallExpression, Expression, LogicalOperator,
            ObjectPropertyKind, Statement,
        },
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
    syntax::operator::{BinaryOperator, UnaryOperator},
};

use super::{
    Body, Part, Result, Source, Term, Translator,
    callbacks::present,
    calls::{is_optional, single},
    copies::{Copies, Search, VISITING, argument, is_function},
    counts::Count,
    identity::SEARCHING,
    part,
    shares::Step,
    stop,
};
use crate::{json, project::Resolved};

const MAX_STEPS: usize = 5;
const GAP: &str = "tells `undefined` from `null` in a list";
const MISSING_GLOBALS: &[&str] = &["structuredClone"];
const NEVER_MISSING: &[&str] = &[
    "all",
    "allSettled",
    "auth",
    "charAt",
    "concat",
    "count",
    "create",
    "delete",
    "endsWith",
    "every",
    "filter",
    "findByID",
    "findGlobal",
    "findIndex",
    "flat",
    "flatMap",
    "has",
    "includes",
    "indexOf",
    "join",
    "lastIndexOf",
    "localeCompare",
    "map",
    "normalize",
    "padEnd",
    "padStart",
    "repeat",
    "replace",
    "replaceAll",
    "reverse",
    "slice",
    "some",
    "sort",
    "split",
    "startsWith",
    "substring",
    "test",
    "toReversed",
    "toSorted",
    "trim",
    "trimEnd",
    "trimStart",
    "update",
    "updateGlobal",
];

fn always_leaves(statement: &Statement<'_>) -> bool {
    let all_leave = |own: &[Statement<'_>]| own.last().is_some_and(always_leaves);
    match statement {
        Statement::BlockStatement(own) => all_leave(&own.body),
        Statement::IfStatement(own) => {
            always_leaves(&own.consequent) && own.alternate.as_ref().is_some_and(always_leaves)
        }
        Statement::ReturnStatement(own) => own.argument.is_some(),
        Statement::ThrowStatement(_) => true,
        Statement::TryStatement(own) => {
            let is_handled = |own: &[Statement<'_>]| all_leave(own);
            own.finalizer
                .as_ref()
                .is_some_and(|own| is_handled(&own.body))
                || all_leave(&own.block.body)
                    && own
                        .handler
                        .as_ref()
                        .is_none_or(|own| is_handled(&own.body.body))
        }
        _ => false,
    }
}

fn is_undefined(copies: &Copies<'_, '_, '_>, value: &Expression<'_>) -> bool {
    match value.get_inner_expression() {
        Expression::Identifier(name) => name.name == "undefined" && copies.is_unknown(name),
        Expression::UnaryExpression(own) => own.operator == UnaryOperator::Void,
        _ => false,
    }
}

fn is_strict(operator: BinaryOperator) -> bool {
    matches!(
        operator,
        BinaryOperator::StrictEquality | BinaryOperator::StrictInequality
    )
}

impl<'t, 'a> Copies<'_, 't, 'a> {
    pub fn can_be_missing(&self, value: &Expression<'a>) -> bool {
        if !self.search.can_go_on() {
            return true;
        }
        if self.is_proven(value) {
            return false;
        }
        match part(value) {
            Some(Part::Call(call)) => return self.can_give_nothing(call),
            Some(Part::Static(member)) => {
                return is_optional(value)
                    || member.property.name != "length" && !self.is_global(&member.object);
            }
            Some(Part::Computed(_)) => return true,
            None => {}
        }
        match value.get_inner_expression() {
            Expression::AssignmentExpression(own) => self.can_be_missing(&own.right),
            Expression::AwaitExpression(own) => self.can_be_missing(&own.argument),
            Expression::ConditionalExpression(own) => {
                self.can_be_missing(&own.consequent) || self.can_be_missing(&own.alternate)
            }
            Expression::Identifier(_) if is_undefined(self, value) => true,
            Expression::Identifier(_) => self
                .symbol(value)
                .is_some_and(|own| self.can_start_missing(own)),
            Expression::LogicalExpression(own) => {
                own.operator == LogicalOperator::And && self.can_be_missing(&own.left)
                    || self.can_be_missing(&own.right)
            }
            Expression::SequenceExpression(own) => own
                .expressions
                .last()
                .is_some_and(|own| self.can_be_missing(own)),
            Expression::UnaryExpression(own) => own.operator == UnaryOperator::Void,
            _ => false,
        }
    }

    fn is_global(&self, object: &Expression<'a>) -> bool {
        matches!(object.get_inner_expression(), Expression::Identifier(own)
            if self.is_unknown(own))
    }

    fn can_give_nothing(&self, call: &CallExpression<'a>) -> bool {
        if let Some((other, source)) = self.called(&call.callee) {
            return other.can_return_nothing(&source);
        }
        match part(&call.callee) {
            Some(Part::Static(_)) if is_optional(&call.callee) => true,
            Some(Part::Static(callee)) => {
                let name = callee.property.name.as_str();
                let is_known = name.starts_with("to")
                    || name.starts_with("getT")
                    || NEVER_MISSING.contains(&name)
                    || self.is_global(&callee.object) && name != "resolve";
                !is_known
            }
            Some(_) => true,
            None => match call.callee.get_inner_expression() {
                Expression::Identifier(name) if self.is_unknown(name) => {
                    MISSING_GLOBALS.contains(&name.name.as_str())
                }
                _ => true,
            },
        }
    }

    fn text_of(&self, value: &Expression<'a>) -> &'a str {
        let source = self.project.files[self.file].source;
        value.get_inner_expression().span().source_text(source)
    }

    fn is_proven(&self, value: &Expression<'a>) -> bool {
        let value = value.get_inner_expression();
        if !matches!(
            value,
            Expression::Identifier(_) | Expression::StaticMemberExpression(_)
        ) {
            return false;
        }
        let nodes = self.semantic().nodes();
        let own = value.span();
        let around = nodes.ancestor_kinds(value.node_id());
        let mut around = around.take_while(|kind| !is_function(*kind));
        around.any(|kind| {
            let test = match kind {
                AstKind::ConditionalExpression(choice)
                    if choice.consequent.span().contains_inclusive(own) =>
                {
                    &choice.test
                }
                AstKind::IfStatement(choice)
                    if choice.consequent.span().contains_inclusive(own) =>
                {
                    &choice.test
                }
                AstKind::LogicalExpression(both)
                    if both.operator == LogicalOperator::And
                        && both.right.span().contains_inclusive(own) =>
                {
                    &both.left
                }
                _ => return false,
            };
            let is_changed = self.symbol(value).is_some_and(|symbol| {
                let mut writes = self.semantic().symbol_references(symbol);
                writes.any(|own| own.is_write())
            });
            !is_changed && self.proves(test, self.text_of(value))
        })
    }

    fn proves(&self, test: &Expression<'a>, name: &str) -> bool {
        match test.get_inner_expression() {
            Expression::LogicalExpression(both) => {
                both.operator == LogicalOperator::And
                    && (self.proves(&both.left, name) || self.proves(&both.right, name))
            }
            Expression::BinaryExpression(own) => match own.left.get_inner_expression() {
                Expression::UnaryExpression(kind) => {
                    own.operator == BinaryOperator::StrictEquality
                        && kind.operator == UnaryOperator::Typeof
                        && self.text_of(&kind.argument) == name
                        && matches!(own.right.get_inner_expression(), Expression::StringLiteral(own)
                            if own.value != "undefined")
                }
                left => {
                    self.text_of(left) == name
                        && match own.operator {
                            BinaryOperator::Inequality => {
                                is_undefined(self, &own.right)
                                    || matches!(own.right, Expression::NullLiteral(_))
                            }
                            BinaryOperator::StrictInequality => is_undefined(self, &own.right),
                            _ => false,
                        }
                }
            },
            test => self.text_of(test) == name,
        }
    }

    fn is_never_undefined(&self, own: &str, steps: usize) -> bool {
        const KINDS: &[&str] = &[
            "bigint", "boolean", "false", "null", "number", "string", "true",
        ];
        let own = own.trim();
        let own = own
            .strip_prefix("Promise<")
            .and_then(|own| own.strip_suffix('>'))
            .unwrap_or(own);
        let is_word = |own: &str| own.chars().all(|own| own.is_alphanumeric() || own == '_');
        !own.is_empty()
            && own.split('|').all(|one| {
                let one = one.trim();
                let one = one.strip_suffix("[]").map_or(one, |_| "null");
                let is_text = one.starts_with(['\'', '"']) && one.ends_with(['\'', '"']);
                KINDS.contains(&one)
                    || is_text
                    || one.parse::<f64>().is_ok()
                    || is_word(one) && steps < MAX_STEPS && self.is_plain_type(one, steps)
            })
    }

    fn is_plain_type(&self, name: &str, steps: usize) -> bool {
        let semantic = self.semantic();
        let Some(symbol) = semantic.scoping().get_root_binding(name.into()) else {
            return name == "Date";
        };
        match semantic.symbol_declaration(symbol).kind() {
            AstKind::TSTypeAliasDeclaration(own) => {
                let source = self.project.files[self.file].source;
                let own = own.type_annotation.span().source_text(source);
                own.starts_with('{') && own.ends_with('}')
                    || self.is_never_undefined(own, steps + 1)
            }
            AstKind::Class(_)
            | AstKind::ImportSpecifier(_)
            | AstKind::TSEnumDeclaration(_)
            | AstKind::TSInterfaceDeclaration(_) => true,
            _ => false,
        }
    }

    pub fn can_return_nothing(&self, source: &Source<'a>) -> bool {
        let text = self.project.files[self.file].source;
        let returns = source.returns.map(|own| own.source_text(text));
        if returns.is_some_and(|own| self.is_never_undefined(own, 0)) {
            return false;
        }
        let falls_through = match source.body {
            Body::Statements(statements) => !statements.last().is_some_and(always_leaves),
            Body::Value(_) => false,
        };
        let returned = self.returned(source);
        falls_through || returned.iter().any(|own| self.can_be_missing(own))
    }

    fn can_start_missing(&self, symbol: SymbolId) -> bool {
        let (other, symbol) = match self.project.resolve(self.file, symbol) {
            Resolved::Local(file, symbol) => (Self { file, ..*self }, symbol),
            _ => return false,
        };
        let semantic = other.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let mut writes = semantic
            .symbol_references(symbol)
            .filter(|own| own.is_write());
        if writes.any(|own| match nodes.parent_kind(own.node_id()) {
            AstKind::AssignmentExpression(own) => other.can_be_missing(&own.right),
            _ => false,
        }) {
            return true;
        }
        match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) => {
                let outer = nodes.parent_kind(nodes.parent_id(declared));
                match (&own.id, &own.init, outer) {
                    (BindingPattern::BindingIdentifier(_), Some(init), _) => {
                        other.can_be_missing(init)
                    }
                    (
                        BindingPattern::BindingIdentifier(_),
                        None,
                        AstKind::ForInStatement(_) | AstKind::ForOfStatement(_),
                    ) => false,
                    _ => true,
                }
            }
            AstKind::FormalParameter(own) => {
                own.initializer.is_none()
                    && !(own.pattern.is_binding_identifier() && other.is_visitor(declared))
            }
            AstKind::CatchParameter(_) | AstKind::Class(_) | AstKind::Function(_) => false,
            _ => true,
        }
    }

    fn is_visitor(&self, declared: NodeId) -> bool {
        let nodes = self.semantic().nodes();
        let function = self.function_around(declared);
        function.is_some_and(|own| {
            matches!(nodes.parent_kind(self.unwrapped(own)), AstKind::CallExpression(call)
                if matches!(part(&call.callee), Some(Part::Static(callee))
                    if VISITING.contains(&callee.property.name.as_str())))
        })
    }

    pub fn is_present_test(&self, test: &Expression<'a>) -> bool {
        let Some((other, source)) = self.function_in(test) else {
            return false;
        };
        let [parameter] = source.parameters.items.as_slice() else {
            return false;
        };
        let (Some(name), Some(body)) = (
            parameter.pattern.get_binding_identifier(),
            single(source.body),
        ) else {
            return false;
        };
        let Expression::BinaryExpression(own) = body.get_inner_expression() else {
            return false;
        };
        let is_item = |value: &Expression<'a>| other.symbol(value) == Some(name.symbol_id());
        let sides = [(&own.left, &own.right), (&own.right, &own.left)];
        parameter.initializer.is_none()
            && own.operator == BinaryOperator::StrictInequality
            && sides.into_iter().any(|(one, two)| {
                is_item(one) && is_undefined(&other, two)
                    || matches!((one.get_inner_expression(), two.get_inner_expression()),
                        (Expression::UnaryExpression(one), Expression::StringLiteral(two))
                            if one.operator == UnaryOperator::Typeof
                                && two.value == "undefined"
                                && is_item(&one.argument))
            })
    }

    pub fn drops_gaps(&self, test: &Expression<'a>) -> bool {
        if self.is_global(test) || self.is_present_test(test) {
            return true;
        }
        let Some((other, source)) = self.function_in(test) else {
            return false;
        };
        let name = source.parameters.items.first();
        let name = name.and_then(|own| own.pattern.get_binding_identifier());
        let (Some(name), Some(mut body)) = (name, single(source.body)) else {
            return false;
        };
        let is_item = |value: &Expression<'a>| other.symbol(value) == Some(name.symbol_id());
        while let Expression::LogicalExpression(own) = body.get_inner_expression()
            && own.operator == LogicalOperator::And
        {
            body = &own.left;
        }
        match body.get_inner_expression() {
            Expression::BinaryExpression(own) => {
                own.operator == BinaryOperator::Inequality
                    && (is_item(&own.left) || is_item(&own.right))
            }
            Expression::UnaryExpression(own) => {
                matches!(own.argument.get_inner_expression(), Expression::UnaryExpression(own)
                    if is_item(&own.argument))
            }
            _ => is_item(body),
        }
    }

    fn tests_nothing(&self, value: &Expression<'a>, own: &Expression<'a>) -> Option<bool> {
        let Expression::BinaryExpression(test) = value.get_inner_expression() else {
            return None;
        };
        let text = |own: &Expression<'a>| {
            let source = self.project.files[self.file].source;
            own.get_inner_expression().span().source_text(source)
        };
        let sides = [(&test.left, &test.right), (&test.right, &test.left)];
        let (_, other) = sides
            .into_iter()
            .find(|(one, _)| is_strict(test.operator) && text(one) == text(own))?;
        match other.get_inner_expression() {
            Expression::NullLiteral(_) => Some(true),
            _ if is_undefined(self, other) => Some(false),
            _ => None,
        }
    }

    fn is_told_apart(&self, test: NodeId, own: &Expression<'a>) -> bool {
        let nodes = self.semantic().nodes();
        let mut top = self.unwrapped(test);
        while let AstKind::LogicalExpression(_) = nodes.parent_kind(top) {
            top = self.unwrapped(nodes.parent_id(top));
        }
        let mut open: Vec<&Expression<'a>> = Vec::new();
        if let AstKind::LogicalExpression(logical) = nodes.kind(top) {
            open.extend([&logical.left, &logical.right]);
        }
        let mut found = [false; 2];
        while let Some(value) = open.pop() {
            match value.get_inner_expression() {
                Expression::LogicalExpression(logical) => {
                    open.extend([&logical.left, &logical.right]);
                }
                _ => {
                    if let Some(is_null) = self.tests_nothing(value, own) {
                        found[usize::from(is_null)] = true;
                    }
                }
            }
        }
        found != [true; 2]
    }

    fn missing_names(&self, value: &Expression<'a>) -> Vec<String> {
        let object = match value.get_inner_expression() {
            Expression::ObjectExpression(object) => object,
            Expression::Identifier(_) => {
                let Some(symbol) = self.symbol(value) else {
                    return Vec::new();
                };
                let semantic = self.semantic();
                let is_changed = semantic.symbol_references(symbol).any(|own| {
                    let parent = semantic.nodes().parent_id(own.node_id());
                    own.is_write()
                        || matches!(semantic.nodes().parent_kind(parent),
                            AstKind::UnaryExpression(own)
                                if own.operator == UnaryOperator::Delete)
                });
                let declared = semantic.scoping().symbol_declaration(symbol);
                match semantic.nodes().kind(declared) {
                    AstKind::VariableDeclarator(own)
                        if own.id.is_binding_identifier() && !is_changed =>
                    {
                        match own.init.as_ref().map(Expression::get_inner_expression) {
                            Some(Expression::ObjectExpression(object)) => object,
                            _ => return Vec::new(),
                        }
                    }
                    _ => return Vec::new(),
                }
            }
            _ => return Vec::new(),
        };
        let mut names = Vec::new();
        for property in &object.properties {
            match property {
                ObjectPropertyKind::ObjectProperty(own) => {
                    let Some(key) = json::key(&own.key) else {
                        continue;
                    };
                    names.retain(|name| *name != key);
                    if self.can_be_missing(&own.value) {
                        names.push(key);
                    }
                }
                ObjectPropertyKind::SpreadProperty(_) => {}
                ObjectPropertyKind::MethodProperty(_) => {}
            }
        }
        names
    }

    fn is_gap_told(&self, test: &BinaryExpression<'a>) -> bool {
        let sides = [(&test.left, &test.right), (&test.right, &test.left)];
        sides.into_iter().any(|(one, two)| {
            let value = match (one.get_inner_expression(), two.get_inner_expression()) {
                (_, Expression::NullLiteral(_)) => one,
                (Expression::UnaryExpression(own), Expression::StringLiteral(name))
                    if own.operator == UnaryOperator::Typeof
                        && matches!(name.value.as_str(), Some("object" | "undefined")) =>
                {
                    &own.argument
                }
                _ if is_undefined(self, two) => one,
                _ => return false,
            };
            let at = self.at(value.get_inner_expression().node_id());
            self.is_told_apart(test.node_id(), value)
                && self.count(value, &[], at) == Count::Missing
        })
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn check_gap(&self, test: &BinaryExpression<'a>) -> Result<()> {
        self.stop_at_gap(test.node_id(), "test", |copies| copies.is_gap_told(test))
    }

    fn stop_at_gap(
        &self,
        node: NodeId,
        name: &'static str,
        test: impl FnOnce(&Copies<'_, '_, 'a>) -> bool,
    ) -> Result<()> {
        let search = Search::for_gaps();
        let copies = Copies::new(self.project, self.file, &search);
        match copies.tested(node, name, test) {
            true => stop(GAP),
            false => Ok(()),
        }
    }

    pub fn check_gap_kind(&self, value: &Expression<'a>) -> Result<()> {
        let node = value.get_inner_expression().node_id();
        self.stop_at_gap(node, "kind", |copies| {
            copies.count(value, &[], copies.at(node)) == Count::Missing
        })
    }

    pub fn check_gap_default(&self, pattern: &BindingPattern<'a>) -> Result<()> {
        let BindingPattern::BindingIdentifier(name) = pattern else {
            return Ok(());
        };
        self.stop_at_gap(name.node_id(), "default", |copies| {
            copies.is_gap_replaced(name.symbol_id())
        })
    }

    pub fn check_gap_search(&self, call: &CallExpression<'a>) -> Result<()> {
        let (Some(Part::Static(callee)), Some(item)) = (part(&call.callee), argument(call, 0))
        else {
            return Ok(());
        };
        if !SEARCHING.contains(&callee.property.name.as_str()) {
            return Ok(());
        }
        self.stop_at_gap(call.node_id(), "search", |copies| {
            let is_nothing = matches!(item.get_inner_expression(), Expression::NullLiteral(_))
                || is_undefined(copies, item);
            let at = copies.at(item.get_inner_expression().node_id());
            is_nothing && copies.count(&callee.object, &[Step::Any], at) == Count::Missing
        })
    }

    pub fn missing_names(&self, value: &Expression<'a>) -> Vec<String> {
        let search = Search::default();
        Copies::new(self.project, self.file, &search).missing_names(value)
    }

    pub fn mark_pairs(&self, pairs: &Expression<'a>) {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let mut found = Vec::new();
        let mut open = vec![(copies, pairs, true)];
        while let Some((copies, value, is_list)) = open.pop() {
            match value.get_inner_expression() {
                Expression::ArrayExpression(array) if is_list => {
                    let items = array.elements.iter().filter_map(|own| own.as_expression());
                    open.extend(items.map(|own| (copies, own, false)));
                }
                Expression::ArrayExpression(array) => {
                    if let [_, value] = array.elements.as_slice()
                        && let Some(value) = value.as_expression()
                        && copies.can_be_missing(value)
                    {
                        found.push((copies.file, array.node_id()));
                    }
                }
                Expression::ConditionalExpression(own) => {
                    open.push((copies, &own.consequent, is_list));
                    open.push((copies, &own.alternate, is_list));
                }
                Expression::AwaitExpression(own) => open.push((copies, &own.argument, is_list)),
                Expression::CallExpression(call) if is_list => {
                    let Some(Part::Static(callee)) = part(&call.callee) else {
                        continue;
                    };
                    let first = argument(call, 0);
                    match (callee.property.name.as_str(), first) {
                        ("all", Some(list)) => open.push((copies, list, true)),
                        (method @ ("flatMap" | "map"), Some(work)) => {
                            if copies.symbol(work).is_none()
                                && let Some((other, source)) = copies.function_in(work)
                            {
                                let returned = other.returned(&source);
                                let is_list = method == "flatMap";
                                open.extend(returned.iter().map(|own| (other, *own, is_list)));
                            }
                        }
                        ("filter" | "sort" | "toSorted", _) => {
                            open.push((copies, &callee.object, true));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        self.project.pairs.borrow_mut().extend(found);
    }

    pub fn present_items(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let (Some(Part::Static(callee)), [test]) = (part(&call.callee), call.arguments.as_slice())
        else {
            return Ok(None);
        };
        let is_present_test = callee.property.name == "filter"
            && test
                .as_expression()
                .is_some_and(|own| copies.is_present_test(own));
        if !is_present_test {
            return Ok(None);
        }
        let mut list = callee.object.get_inner_expression();
        if let Expression::AwaitExpression(own) = list
            && let Some(Part::Call(all)) = part(&own.argument)
            && self.is_global_member(&all.callee)
            && let Some(Part::Static(name)) = part(&all.callee)
            && name.property.name == "all"
            && let Some(own) = argument(all, 0)
        {
            list = own.get_inner_expression();
        }
        match list {
            Expression::ArrayExpression(array)
                if std::ptr::eq(list, callee.object.get_inner_expression()) =>
            {
                let mut items = Vec::new();
                for element in &array.elements {
                    let Some(element) = element.as_expression() else {
                        return Ok(None);
                    };
                    let term = self.value(element)?;
                    items.push(self.json_option(&term, false)?);
                }
                Ok(Some(present(&items)))
            }
            _ => {
                let Some(Part::Call(call)) = part(list) else {
                    return Ok(None);
                };
                let (Some(Part::Static(inner)), Some(work)) =
                    (part(&call.callee), argument(call, 0))
                else {
                    return Ok(None);
                };
                if inner.property.name != "map" {
                    return Ok(None);
                }
                let before = self.clone();
                self.dropping = Some(work.span());
                let term = self.value(&callee.object)?;
                if self.dropping.is_some() {
                    *self = before;
                    return Ok(None);
                }
                Ok(Some(term))
            }
        }
    }
}
