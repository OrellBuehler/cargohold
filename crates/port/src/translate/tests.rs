use std::fs;

use oxc::allocator::Allocator;
use serde_json::{Value, json};

use super::translate;
use crate::{
    graph::{Graph, Node, NodeKind},
    project::{Project, SiteKind},
    shapes::{
        ACCESS, AFTER_CHANGE, BEFORE_CHANGE, CONDITION, DEFAULT_VALUE, ENDPOINT, FIELD_HOOK,
        HEADERS, Signature, TASK, URL, VALIDATE, WORKFLOW,
    },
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
        "calls `payload.count` without `collection`"
    );
    assert_eq!(
        reason(
            &ACCESS,
            "let count = 0\nconst rule = () => { count += 1; return true }"
        ),
        "uses the variable `count`, which changes"
    );
    assert_eq!(
        reason(&ACCESS, "const rule = ({ req }) => req.user == req.data"),
        "uses `==`"
    );
}

#[test]
fn calls_of_the_local_api_wait() {
    let (output, body) = port(
        &ACCESS,
        "const rule = async ({ req, id }) => {
            const { totalDocs } = await req.payload.count({
                collection: 'posts',
                where: { author: { equals: req.user.id } },
                overrideAccess: true,
                req,
            })
            return totalDocs < 5
        }",
    )
    .unwrap();
    assert_eq!(output, "Result<bool>");
    assert_eq!(
        body,
        "let source = args.req.cms.count(Count::new(\"posts\")\
         .filter(field(\"author\").equals(args.req.user.prop(\"id\").cloned()))\
         .override_access(true).req(&args.req)).await?;\n\
         Ok(source.total_docs < 5)"
    );
}

#[test]
fn a_changed_document_is_kept_when_nothing_is_returned() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data, req }) => {
                if (!req.user) return
                data.owner = req.user.id
                data.tags.push('new')
                delete data.draft
            }"
        ),
        "if args.req.user.is_none() {\nreturn Some(args.data);\n}\n\
         args.data.assign(\"owner\", args.req.user.prop(\"id\"));\n\
         args.data.append_at(&[\"tags\"], \"new\");\n\
         args.data.shift_remove(\"draft\");\n\
         Some(args.data)"
    );
}

#[test]
fn a_value_that_two_places_share_is_not_changed_in_one() {
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data, req }) => {
                const calls = req.context.calls
                calls.push(1)
                return data
            }"
        ),
        "changes a value that is also kept elsewhere"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const meta = {}
                data.meta = meta
                meta.title = 'x'
                return data
            }"
        ),
        "changes a value after it was stored"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const title = data.title
                data.title = 'x'
                data.old = title
                return data
            }"
        ),
        "reads \"title\" after it changed"
    );
}

#[test]
fn variables_loops_and_lists_are_ported() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data, operation }) => {
                let total = 0
                for (const item of data.items) {
                    if (item.isFree) continue
                    total += item.price
                }
                for (let i = 0; i < 2; i++) total += i
                switch (operation) {
                    case 'create':
                        data.total = total
                        break
                    default:
                        data.all = [...data.items, total]
                }
                return data
            }"
        ),
        "let mut total: Option<Value> = Some(json!(0));\n\
         for item in args.data.prop(\"items\").list().into_iter().flatten() {\n\
         if item.prop(\"isFree\").is_truthy() {\ncontinue;\n}\n\
         total = Some(add(&total, item.prop(\"price\")));\n}\n\
         for i in 0..2 {\ntotal = Some(add(&total, i));\n}\n\
         if args.operation == Operation::Create {\n\
         args.data.assign(\"total\", &total);\n\
         } else {\n\
         let value = join_lists([args.data.prop(\"items\").cloned(), \
         Some(json!([total.clone()]))]);\n\
         args.data.assign(\"all\", value);\n}\n\
         Some(args.data)"
    );
}

#[test]
fn helpers_get_a_value_they_wait_for_once() {
    let (output, body) = port(
        &ACCESS,
        "const isOpen = (doc) => doc.status === 'open' && doc.public === true
        const rule = async ({ req, id }) =>
            isOpen(await req.payload.findByID({ collection: 'posts', id }))",
    )
    .unwrap();
    assert_eq!(output, "Result<bool>");
    assert_eq!(
        body,
        "let doc = args.req.cms.find_by_id(FindById::new(\"posts\", args.id.to_id())).await?;\n\
         Ok(doc.prop(\"status\").is(\"open\") && doc.prop(\"public\").is(true))"
    );
}

#[test]
fn caught_errors_do_not_leave_the_function() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                let data = {}
                try {
                    if (typeof req.json === 'function') data = await req.json()
                } catch {}
                try {
                    await req.payload.create({ collection: 'posts', data })
                } catch (error) {
                    req.payload.logger.error({ err: error, msg: 'failed' })
                }
                return Response.json({ ok: true })
            }"
        ),
        "let mut data: Option<Value> = Some(json!({}));\n\
         let _ = run_async(async {\ndata = Some(read_json(&req).await?);\nOk(())\n}).await;\n\
         if let Err(error) = run_async(async {\n\
         req.cms.create(Create::new(\"posts\", data.to_object())).await?;\nOk(())\n}).await {\n\
         log::error(format!(\"failed: {}\", error));\n}\n\
         json_response(StatusCode::OK, &json!({ \"ok\": true }))"
    );
}

#[test]
fn tasks_take_what_they_use_from_the_workflow() {
    assert_eq!(
        body(
            &WORKFLOW,
            "const rule = async ({ job, tasks, inlineTask }) => {
                const title = job.input.title + '!'
                await inlineTask('1', {
                    retries: 2,
                    task: async ({ req }) => {
                        await req.payload.create({ collection: 'posts', data: { title }, req })
                        return { output: {} }
                    },
                })
                await tasks.notify('2', { input: { title } })
            }"
        ),
        "let title = format!(\"{}!\", args.job.prop(\"input\").prop(\"title\").to_text());\n\
         args.tasks.start(RunTask { id: \"1\".into(), input: Document::new(), \
         retries: Some(Retries::from(2)), task: TaskReference::Inline(Function::new({\n\
         let title = title.clone();\n\
         move |args: TaskArgs| {\nlet title = title.clone();\n\
         run_async(async move {\n\
         args.req.cms.create(Create::new(\"posts\", Document::new().with(\"title\", &title))\
         .req(&args.req)).await?;\nOk(Document::new())\n})\n}\n})) }).await?;\n\
         args.tasks.run(\"notify\", \"2\", Document::new().with(\"title\", &title)).await?;\n\
         Ok(())"
    );
}

#[test]
fn a_task_reads_the_job_as_it_changes_it() {
    assert_eq!(
        body(
            &TASK,
            "const rule = async ({ job, req }) => {
                const updated = await req.payload.update({
                    collection: 'payload-jobs',
                    id: job.id,
                    data: { done: true },
                })
                job.input = updated.input
                return { output: { count: job.input.count } }
            }"
        ),
        "let mut job = Document::clone(&args.job);\n\
         let updated = args.req.cms.update_by_id(UpdateById::new(\"payload-jobs\", \
         job.prop(\"id\").to_id(), document! { \"done\": true })).await?;\n\
         job.assign(\"input\", updated.prop(\"input\"));\n\
         Ok(Document::new().with(\"count\", job.prop(\"input\").prop(\"count\")))"
    );
}

#[test]
fn the_cache_of_next_is_left_to_the_site() {
    assert_eq!(
        body(
            &AFTER_CHANGE,
            "import { revalidatePath } from 'next/cache'
            const rule = ({ doc, req: { payload } }) => {
                payload.logger.info(`Changed ${doc.slug}`)
                revalidatePath(`/${doc.slug}`)
                return doc
            }"
        ),
        "log::info(format!(\"Changed {}\", args.doc.prop(\"slug\").to_text()));\n\
         revalidate_path(format!(\"/{}\", args.doc.prop(\"slug\").to_text()));\n\
         Some(args.doc)"
    );
}

#[test]
fn a_promise_with_a_timer_sleeps() {
    let (output, body) = port(
        &DEFAULT_VALUE,
        "const rule = () => new Promise((resolve) => setTimeout(() => resolve('later'), 50))",
    )
    .unwrap();
    assert_eq!(output, "Result<Value>");
    assert_eq!(body, "sleep(50).await;\nOk(Value::from(\"later\"))");
}

#[test]
fn invalid_fields_are_named_in_the_error() {
    assert_eq!(
        body(
            &VALIDATE,
            "const rule = (value, { req }) => {
                throw new ValidationError(
                    { collection: 'posts', errors: [{ message: `No ${value}`, path: 'slug' }] },
                    req.t,
                )
            }"
        ),
        "Err(Error::validation(&args.req.i18n, Some(Entity::Collection(\"posts\")), None, \
         vec![field_error(\"slug\", format!(\"No {}\", args.value.to_text()))]))"
    );
}
