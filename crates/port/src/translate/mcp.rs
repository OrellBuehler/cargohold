use oxc::ast::ast::{AssignmentExpression, AssignmentTarget, Expression, ObjectExpression};
use oxc::syntax::operator::AssignmentOperator;

use super::{
    Kind, Result, Term, Translator, can_fail,
    members::MCP_ITEM,
    stop,
    values::{Property, bare},
    waits,
};

const REQ: &str = "args.req";

impl<'a> Translator<'_, 'a> {
    pub fn authorized_mcp(&mut self, object: &ObjectExpression<'a>) -> Result<String> {
        let mut items = None;
        let mut override_access = None;
        for property in self.properties(object)? {
            match property {
                Property::Value(key, value) if key == "items" => {
                    items = Some(self.mcp_items(value)?);
                }
                Property::Value(key, value) if key == "overrideAccess" => {
                    override_access = Some(self.condition(value)?.into_code());
                }
                _ => return stop("authorizes a request of MCP in an unusual way"),
            }
        }
        let (Some(items), Some(override_access)) = (items, override_access) else {
            return stop("authorizes a request of MCP in an unusual way");
        };
        Ok(format!(
            "AuthorizedMcp {{ items: {items}, override_access: {override_access}, \
             user: {REQ}.user.clone() }}"
        ))
    }

    fn mcp_items(&mut self, value: &Expression<'a>) -> Result<String> {
        match value.get_inner_expression() {
            Expression::ArrayExpression(list) if list.elements.is_empty() => {
                Ok("Vec::new()".into())
            }
            Expression::ConditionalExpression(choice) => {
                let test = self.condition(&choice.test)?.into_code();
                let own = self.mcp_items(&choice.consequent)?;
                let other = self.mcp_items(&choice.alternate)?;
                Ok(format!("if {test} {{ {own} }} else {{ {other} }}"))
            }
            value => {
                let term = self.value(value)?;
                match (term.kind, term.is_place) {
                    (Kind::McpItems, true) => Ok(format!("{}.clone()", term.code)),
                    (Kind::McpItems, false) => Ok(bare(&term.code).into()),
                    _ => stop("gives a client of MCP other items"),
                }
            }
        }
    }

    pub fn some_mcp_items(&mut self, items: &Term, test: &Expression<'a>) -> Result<Term> {
        let kind = Kind::Fields(MCP_ITEM);
        let (test, shown) = self.visited(test, kind, items, |own, given| {
            Ok(own.test(test, given)?.into_code())
        })?;
        let (counted, alone) = (shown.counted(), shown.alone());
        let code = format!(
            "{}.iter(){counted}.filter(|{}| {test}){alone}.cloned().collect::<Vec<_>>()",
            items.code,
            shown.borrowed(false)
        );
        Ok(Term::new(code, Kind::McpItems))
    }

    pub fn set_user(
        &mut self,
        assignment: &AssignmentExpression<'a>,
        right: &Expression<'a>,
    ) -> Result<Option<String>> {
        let AssignmentTarget::StaticMemberExpression(member) = &assignment.left else {
            return Ok(None);
        };
        if member.property.name != "user" {
            return Ok(None);
        }
        let req = self.value(&member.object)?;
        if req.kind != Kind::Request {
            return Ok(None);
        }
        if assignment.operator != AssignmentOperator::Assign || self.is_in_callback {
            return stop("changes the user of a request in an unusual way");
        }
        let decides = self.decides_user && req.code == REQ;
        if !decides && !self.is_own_request(&member.object, &req) {
            return stop("changes the user of a request for others");
        }
        let term = self.value(right)?;
        let user = self.user_of(&term)?;
        self.change_request(&req)?;
        let code = &req.code;
        self.forget(&format!("{code}.user"), "`user`");
        let (user, before) = match waits(&user) || can_fail(&user) {
            true => {
                let name = self.name("user");
                (name.clone(), format!("let {name} = {user};\n"))
            }
            false => (user, String::new()),
        };
        Ok(Some(format!(
            "{before}{code} = {code}.with(|parts| parts.user = {user});"
        )))
    }
}
