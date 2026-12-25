use std::fs;

use oxc::allocator::Allocator;
use serde_json::{Value, json};

use super::translate;
use crate::{
    graph::{Graph, Node, NodeKind},
    project::{Project, SiteKind},
    shapes::{ACCESS, CONDITION, ENDPOINT, FIELD_HOOK, HEADERS, Signature, URL, VALIDATE},
};

fn port(signature: &Signature, source: &str) -> Result<(String, String), String> {
    let folder = std::env::temp_dir().join(format!(
        "cargohold-translate-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("rule.ts");
    fs::write(&path, source).unwrap();
    let allocator = Allocator::default();
    let project = Project::load(&allocator, &folder, std::slice::from_ref(&path));
    fs::remove_dir_all(&folder).unwrap();
    let project = project.unwrap();
    let functions: Vec<(usize, String)> = (0..project.sites.len())
        .filter(|site| project.sites[*site].kind == SiteKind::Function)
        .filter_map(|site| Some((site, project.binding(site)?.name)))
        .collect();
    let mut environment: Vec<(String, Value)> = functions
        .iter()
        .enumerate()
        .map(|(index, (_, name))| (name.clone(), json!({ "$": index })))
        .collect();
    environment.push(("roles".into(), json!(["admin", "editor"])));
    environment.push(("slug".into(), json!("posts")));
    let nodes: Vec<Node> = functions
        .iter()
        .map(|(site, name)| Node {
            kind: NodeKind::Function {
                name: name.clone(),
                source: None,
                environment: environment.clone(),
                properties: Vec::new(),
            },
            site: Some(*site),
            call: None,
        })
        .collect();
    let graph = Graph {
        configs: Vec::new(),
        nodes,
        references: Vec::new(),
    };
    let rule = functions
        .iter()
        .position(|(_, name)| name == "rule")
        .unwrap();
    translate(&project, &graph, &graph.nodes[rule], signature, false)
        .map(|function| (function.output, function.body))
}

fn body(signature: &Signature, source: &str) -> String {
    port(signature, source).unwrap().1
}

fn reason(signature: &Signature, source: &str) -> String {
    port(signature, source).unwrap_err()
}

#[test]
fn access_rules_become_conditions() {
    assert_eq!(
        body(&ACCESS, "const rule = ({ req: { user } }) => Boolean(user)"),
        "args.req.user.is_some()"
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req }) => !req.user || req.user?.role === 'admin'"
        ),
        r#"args.req.user.is_none() || args.req.user.prop("role").is("admin")"#
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req: { user } }) => user?.roles?.includes('admin')"
        ),
        r#"args.req.user.prop("roles").includes("admin")"#
    );
}

#[test]
fn a_rule_that_returns_a_filter_returns_access() {
    let (output, body) = port(
        &ACCESS,
        "const rule = ({ req: { user } }) => {
            if (user) return true
            return { _status: { equals: 'published' } }
        }",
    )
    .unwrap();
    assert_eq!(output, "Access");
    assert_eq!(
        body,
        "if args.req.user.is_some() {\nreturn Access::Allow;\n}\n\
         Access::Where(field(\"_status\").equals(\"published\"))"
    );
}

#[test]
fn own_functions_and_constants_are_written_out() {
    assert_eq!(
        body(
            &ACCESS,
            "const slug = 'posts'
            const isUser = (user) => {
                if (!user) {
                    return false
                }
                return user.collection === slug
            }
            const rule = ({ req }) => isUser(req.user)"
        ),
        r#"args.req.user.is_some() && args.req.user.prop("collection").is("posts")"#
    );
    assert_eq!(
        body(
            &CONDITION,
            "const roles = ['admin', 'editor']\nconst rule = (data) => roles.includes(data.role)"
        ),
        r#"["admin", "editor"].iter().any(|item| args.data.prop("role").is(item))"#
    );
}

#[test]
fn functions_with_several_steps_are_written_out_where_their_answer_is_returned() {
    assert_eq!(
        body(
            &URL,
            "const preview = ({ slug, req }) => {
                if (slug === undefined) return null
                const path = encodeURIComponent(slug)
                const search = new URLSearchParams({ path, key: process.env.KEY || '' })
                return `/preview?${search.toString()}`
            }
            const rule = ({ data, req }) => preview({ slug: data?.slug, req })"
        ),
        "if args.data.prop(\"slug\").is_undefined() {\nreturn None;\n}\n\
         let path = encode_uri_component(args.data.prop(\"slug\"));\n\
         let search = search_params(Document::new().with(\"path\", &path)\
         .with(\"key\", env::var(\"KEY\").ok().truthy_or(\"\")));\n\
         Some(format!(\"/preview?{}\", search))"
    );
}

#[test]
fn lists_are_searched_and_changed() {
    assert_eq!(
        body(
            &ACCESS,
            "const hasRole = (all, user) => all.some((role) => user?.roles?.some((own) => own === role))
            const rule = ({ req }) => hasRole(['admin'], req.user)"
        ),
        r#"args.req.user.prop("roles").list().is_some_and(|items| items.iter().any(|own| own.is("admin")))"#
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req: { user } }) => ({ tenant: { in: user.tenants.map(({ tenant }) => tenant) } })"
        ),
        "Access::Where(field(\"tenant\").is_in(args.req.user.prop(\"tenants\").list()\
         .map(|items| items.iter().map(|item| item.prop(\"tenant\").cloned()).collect::<Value>())))"
    );
}

#[test]
fn the_first_true_side_decides_like_in_javascript() {
    assert_eq!(
        body(&FIELD_HOOK, "const rule = ({ value }) => value || 'none'"),
        r#"args.value.truthy_or("none")"#
    );
    assert_eq!(
        body(&FIELD_HOOK, "const rule = ({ value }) => value ?? 'none'"),
        r#"args.value.defined_or("none")"#
    );
}

#[test]
fn a_thrown_error_makes_the_function_return_a_result() {
    let (output, body) = port(
        &VALIDATE,
        "const rule = (value) => {
            if (value === 'x') throw new APIError('No', 400)
            return value ? true : 'Missing'
        }",
    )
    .unwrap();
    assert_eq!(output, "Result<Validity>");
    assert_eq!(
        body,
        "if args.value.is(\"x\") {\nreturn Err(Error::api(\"No\", StatusCode::BAD_REQUEST));\n}\n\
         if args.value.is_truthy() { Ok(Validity::Valid) } else { Ok(Validity::from(\"Missing\")) }"
    );
}

#[test]
fn answers_and_headers_are_ported() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = (req) => Response.json({ id: req.routeParams.id })"
        ),
        r#"json_response(StatusCode::OK, &Document::new().with("id", req.route_params.prop("id")))"#
    );
    assert_eq!(
        body(
            &HEADERS,
            "const rule = ({ headers }) => { headers.set('X-Own', 'yes') }"
        ),
        "headers.insert(\"x-own\", HeaderValue::from_static(\"yes\"));\nheaders"
    );
}

#[test]
fn what_has_no_rule_is_left_with_a_reason() {
    assert_eq!(
        reason(
            &ACCESS,
            "const rule = async ({ req }) => (await req.payload.count({})) > 0"
        ),
        "waits for `req.payload.count({})`"
    );
    assert_eq!(
        reason(
            &ACCESS,
            "let count = 0\nconst rule = () => { count += 1; return true }"
        ),
        "uses `count += 1`"
    );
    assert_eq!(
        reason(&ACCESS, "const rule = ({ req }) => req.user == req.data"),
        "uses `==`"
    );
}
