use std::fs;

use oxc::allocator::Allocator;
use serde_json::{Value, json};

use super::{blockers, copies::KEPT, replaced, translate};
use crate::{
    graph::{Graph, Node, NodeKind},
    literals,
    project::{Project, SiteKind},
    rust::snake,
    shapes::{
        ACCESS, AFTER_CHANGE, AFTER_OPERATION, BEFORE_CHANGE, BEFORE_EXPORT, BEFORE_OPERATION,
        CONDITION, DEFAULT_VALUE, ENDPOINT, FIELD_HOOK, HEADERS, Signature, TASK, URL, VALIDATE,
        WORKFLOW,
        plugins::{
            ACCESS_RESULT, AUTHORIZE, CHANGE_EXPORT, LIMIT, PROMPT, RESOURCE, RESPONSE,
            STRIPE_WEBHOOK, TOOL,
        },
    },
};

fn port(signature: &Signature, source: &str) -> Result<(String, String), Vec<String>> {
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
    environment.push(("words".into(), json!({ "$": functions.len() })));
    let mut nodes: Vec<Node> = functions
        .iter()
        .map(|(site, name)| Node {
            changes: None,
            place: None,
            kind: NodeKind::Function {
                name: name.clone(),
                source: None,
                environment: environment.clone(),
                properties: Vec::new(),
            },
            site: Some(*site),
            call: None,
            result: None,
            schema: None,
        })
        .collect();
    nodes.push(Node {
        changes: None,
        place: None,
        kind: NodeKind::Other {
            name: "RegExp".into(),
            text: r"/\s+/g".into(),
            items: None,
        },
        site: None,
        call: None,
        result: None,
        schema: None,
    });
    let mut graph = Graph {
        choices: Default::default(),
        decisions: Default::default(),
        environment: Vec::new(),
        files: Vec::new(),
        configs: Vec::new(),
        used: nodes.len(),
        nodes,
        captured: Default::default(),
        literals: Default::default(),
        references: Vec::new(),
        root: Default::default(),
        schemas: Vec::new(),
        variables: Default::default(),
        written: Vec::new(),
    };
    literals::add(&mut graph, &project);
    let rule = functions
        .iter()
        .position(|(_, name)| name == "rule")
        .unwrap();
    let node = &graph.nodes[rule];
    let translated = translate(&project, &graph, node, signature, false, None);
    let translated = translated.map_err(|reason| {
        let all = blockers(&project, &graph, node, signature, false, None, reason);
        all.iter().map(ToString::to_string).collect()
    });
    translated.map(|function| {
        let mut body = String::new();
        for helper in &function.helpers {
            let is_async = if helper.is_async { "async " } else { "" };
            body.push_str(&format!(
                "{is_async}fn {}{} {{\n{}\n}}\n",
                helper.token, helper.signature, helper.body
            ));
        }
        body.push_str(&function.body);
        for state in &function.states {
            let name = project.files[state.file]
                .semantic
                .scoping()
                .symbol_name(state.symbol);
            body = replaced(&body, &state.lock, &format!("lock_{}", snake(name)));
        }
        for helper in &function.helpers {
            body = replaced(&body, &helper.token, &snake(&helper.name));
        }
        (function.output, body)
    })
}

fn body(signature: &Signature, source: &str) -> String {
    port(signature, source).unwrap().1
}

fn reasons(signature: &Signature, source: &str) -> Vec<String> {
    port(signature, source).unwrap_err()
}

fn reason(signature: &Signature, source: &str) -> String {
    reasons(signature, source).swap_remove(0)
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
fn the_length_of_a_constant_text_is_known() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const prefix = '🚚 '
                data.name = data.name.slice(prefix.length)
                return data
            }"
        ),
        "let value = args.data.prop(\"name\").slice(3, None::<Value>);\n\
         args.data.assign(\"name\", value);\n\
         Some(args.data)"
    );
}

#[test]
fn functions_with_several_steps_become_functions_of_their_file() {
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
        "fn preview(slug: Option<&Value>) -> Option<Value> {\n\
         if slug.is_undefined() {\nreturn Some(Value::Null);\n}\n\
         let path = encode_uri_component(slug);\n\
         let search = search_params(Document::new().with(\"path\", &path)\
         .with(\"key\", env::var(\"KEY\").ok().truthy_or(\"\")));\n\
         Some(Value::from(format!(\"/preview?{}\", search)))\n}\n\
         preview(args.data.prop(\"slug\")).string()"
    );
}

#[test]
fn functions_of_a_file_take_and_return_what_their_types_say() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const hasRole = (user, role: string): boolean => {
                if (!user) return false
                const roles = user.roles ?? []
                return roles.includes(role)
            }
            const rule = ({ data, req }) => {
                if (!hasRole(req.user, 'admin')) data.status = 'draft'
                return data
            }"
        ),
        "fn has_role(user: Option<&User>, role: Option<&Value>) -> bool {\n\
         if user.is_none() {\nreturn false;\n}\n\
         let roles = user.prop(\"roles\").defined_or(json!([]));\nroles.includes(role)\n}\n\
         if !has_role(args.req.user.as_ref(), Some(&Value::from(\"admin\"))) {\n\
         args.data.assign(\"status\", \"draft\");\n}\nSome(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const nameOf = async (id: number, day: Date, req) => {
                const page = await req.payload.findByID({ collection: 'pages', id, req })
                const year = day.getFullYear()
                return `${page.title} ${year}`
            }
            const rule = async ({ data, req }) => {
                data.name = await nameOf(data.page, new Date(data.day), req)
                return data
            }"
        ),
        "async fn name_of(id: Option<&Value>, day: f64, req: &Req) -> Result<Option<Value>> {\n\
         let page = req.cms.find_by_id(FindById::new(\"pages\", id.to_id()).req(req)).await?;\n\
         let year = get_full_year(day);\n\
         Ok(Some(Value::from(format!(\"{} {}\", page.prop(\"title\").to_text(), year.to_text()))))\n}\n\
         let value = name_of(args.data.prop(\"page\"), time_of(args.data.prop(\"day\")), &args.req)\
         .await?;\nargs.data.assign(\"name\", value);\nOk(Some(args.data))"
    );
}

#[test]
fn functions_that_change_what_they_get_are_written_out() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const fill = (data) => {
                const title = data.title
                data.slug = title
                data.name = title
            }
            const rule = ({ data }) => {
                fill(data)
                return data
            }"
        ),
        "{\nlet value = args.data.prop(\"title\").cloned();\n\
         args.data.assign(\"slug\", value);\n\
         let value = args.data.prop(\"title\").cloned();\n\
         args.data.assign(\"name\", value);\n}\nSome(args.data)"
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
                const calls = data.calls ?? req.context.calls
                calls.push(1)
                return data
            }"
        ),
        KEPT
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const meta = {}
                if (data.isNew) data.meta = meta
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
                const nodes = new Map(data.items.map((item) => [item.id, { id: item.id, children: [] }]))
                const roots = []
                for (const item of data.items) {
                    const node = nodes.get(item.id)
                    const parent = nodes.get(item.parent)
                    if (parent) parent.children.push(node)
                    else roots.push(node)
                }
                return { ...data, roots }
            }"
        ),
        KEPT
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const title = data.title
                data.title = 'x'
                data.old = title
                return data
            }"
        ),
        "let title = args.data.prop(\"title\").cloned();\n\
         args.data.assign(\"title\", \"x\");\n\
         args.data.assign(\"old\", &title);\n\
         Some(args.data)"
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
         for item in args.data.prop(\"items\").each().iter() {\n\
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
fn tasks_see_the_changed_job_of_the_workflow() {
    let workflow = |rest: &str| {
        format!(
            "const rule = async ({{ job, inlineTask }}) => {{
                job.input = {{ count: 1 }}
                await inlineTask('1', {{
                    task: async ({{ req }}) => {{
                        job.input.count = 2
                        await req.payload.update({{
                            collection: 'payload-jobs', id: job.id, data: {{ input: job.input }},
                        }})
                        return {{ output: {{}} }}
                    }},
                }})
                {rest}
            }}"
        )
    };
    assert_eq!(
        body(&WORKFLOW, &workflow("")),
        "let mut job = Document::clone(&args.job);\n\
         job.assign(\"input\", json!({ \"count\": 1 }));\n\
         args.tasks.inline(\"1\", Document::new(), {\n\
         let job = job.clone();\n\
         move |args: TaskArgs| {\nlet mut job = job.clone();\n\
         run_async(async move {\n\
         job.assign_at(&[\"input\", \"count\"], 2);\n\
         args.req.cms.update_by_id(UpdateById::new(\"payload-jobs\", job.prop(\"id\").to_id(), \
         Document::new().with(\"input\", job.prop(\"input\")))).await?;\n\
         Ok(Document::new())\n})\n}\n}).await?;\n\
         Ok(())"
    );
    assert_eq!(
        reason(&WORKFLOW, &workflow("console.log(job.input)")),
        "runs a task that changes a value which is read later"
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
            "import { revalidatePath, revalidateTag } from 'next/cache'
            const rule = ({ doc, req: { payload } }) => {
                payload.logger.info(`Changed ${doc.slug}`)
                revalidatePath(`/${doc.slug}`)
                revalidateTag('pages-sitemap', 'max')
                return doc
            }"
        ),
        "log::info(format!(\"Changed {}\", args.doc.prop(\"slug\").to_text()));\n\
         revalidate_path(&args.req, format!(\"/{}\", args.doc.prop(\"slug\").to_text()));\n\
         revalidate_tag_as(&args.req, \"pages-sitemap\", \"max\");\n\
         Some(args.doc)"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "import { revalidatePath, revalidateTag } from 'next/cache'
            const clear = async (path, req) => {
                await req.payload.find({ collection: 'pages', req })
                revalidatePath(path, 'layout')
            }
            const forget = (tag) => {
                const name = `${tag}-sitemap`
                revalidateTag(name)
            }
            const rule = async (req) => {
                await clear(req.query.path, req)
                forget(req.query.tag)
                return new Response('done')
            }"
        ),
        "async fn clear(path: Option<&Value>, req: &Req) -> Result<()> {\n\
         req.cms.find(Find::new(\"pages\").req(req)).await?;\n\
         revalidate_path_as(req, path, \"layout\");\n\
         Ok(())\n\
         }\n\
         fn forget(tag: Option<&Value>) {\n\
         let name = format!(\"{}-sitemap\", tag.to_text());\n\
         revalidate_tag(None::<&Req>, &name);\n\
         }\n\
         clear(req.query.prop(\"path\"), &req).await?;\n\
         forget(req.query.prop(\"tag\"));\n\
         text_response(StatusCode::OK, \"done\")"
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

#[test]
fn patterns_replace_test_and_match() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            r"const words = /\s+/g
            const slug = (text: string) => text.trim().replace(words, '-').replace(/[^\w-]+/g, '')
            const rule = ({ value }) => slug(value).toLowerCase()"
        ),
        r#"args.value.trimmed().replaced(pattern!(r"\s+", "g"), "-").replaced(pattern!(r"[^\w-]+", "g"), "").lower_case().to_json()"#
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            r"const rule = ({ value }) => {
                if (!/^v\d/i.test(value)) return value.split(/,/)
                return value.match(/(\d+)/)?.[1]
            }"
        ),
        "if !pattern!(r\"^v\\d\", \"i\").test(&args.value) {\n\
         return args.value.split(pattern!(\",\"));\n}\n\
         args.value.found(pattern!(r\"(\\d+)\")).prop(1).cloned()"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            r"const rule = ({ value }) =>
                value.replace(/\b(\w)/g, (_, letter) => letter.toUpperCase())"
        ),
        r#"args.value.replaced_with(pattern!(r"\b(\w)", "g"), |found| found.group(1).upper_case().to_text()).to_json()"#
    );
    assert_eq!(
        reason(
            &FIELD_HOOK,
            r"const words = /\s+/g
            const rule = ({ value }) => words.test(value)"
        ),
        "uses a pattern that keeps the place of its last match"
    );
    assert_eq!(
        reason(
            &FIELD_HOOK,
            "const rule = ({ value }) => value.match(/(?<x>a)/)?.groups?.x"
        ),
        "reads `groups` of a match"
    );
}

#[test]
fn dates_are_compared_as_numbers() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const now = new Date()
                if (new Date(data.endsAt) < now) data.endedAt = now
                data.checkedAt = new Date().toISOString()
                return data
            }"
        ),
        "let now = now_ms();\n\
         if time_of(args.data.prop(\"endsAt\")) < now {\n\
         args.data.assign(\"endedAt\", iso_date(now));\n}\n\
         args.data.assign(\"checkedAt\", now_iso());\n\
         Some(args.data)"
    );
    assert_eq!(
        reason(&FIELD_HOOK, "const rule = () => `on ${new Date()}`"),
        "writes a date as a text"
    );
}

#[test]
fn numbers_are_parsed_and_rounded() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => Math.max(0, parseFloat(value)).toFixed(2)"
        ),
        "Some(Value::from(to_fixed(largest([0.0, parse_float(&args.value)]), 2)))"
    );
}

#[test]
fn field_hooks_change_other_fields() {
    let (output, body) = port(
        &FIELD_HOOK,
        "const rule = ({ siblingData }) => {
            delete siblingData.fullName
        }",
    )
    .unwrap();
    assert_eq!(output, "FieldHookOutput");
    assert_eq!(
        body,
        "FieldHookOutput::default().remove_sibling(\"fullName\")"
    );
    assert_eq!(
        self::body(
            &FIELD_HOOK,
            "const rule = ({ data, siblingData, value }) => {
                if (value) siblingData.title = value
                data.seo.length = 5
                return String(value)
            }"
        ),
        "let mut output = FieldHookOutput::default();\n\
         if args.value.is_truthy() {\n\
         output.sibling_data.push((\"title\".into(), args.value.clone()));\n}\n\
         output = output.set(\"seo.length\", 5);\n\
         FieldHookOutput { value: Some(Value::from(args.value.to_text())), ..output }"
    );
    assert_eq!(
        reason(
            &FIELD_HOOK,
            "const rule = ({ siblingData }) => {
                siblingData.title = 'a'
                return siblingData.title
            }"
        ),
        "reads `title` after it changed"
    );
}

#[test]
fn hooks_before_an_operation_keep_its_arguments() {
    let (output, body) = port(
        &BEFORE_OPERATION,
        "const rule = ({ args, operation, req }) => {
            if (operation === 'updateByID') req.context.isUpdate = true
            return args
        }",
    )
    .unwrap();
    assert_eq!(output, "Option<OperationArgs>");
    assert_eq!(
        body,
        "if args.operation == HookOperation::UpdateById {\n\
         args.req.context.assign(\"isUpdate\", true);\n}\nNone"
    );
}

#[test]
fn hooks_before_an_operation_change_its_data_and_file() {
    let body = |code: &str| port(&BEFORE_OPERATION, code).unwrap().1;
    assert_eq!(
        body(
            "const rule = ({ operation, req }) => {
                if (operation !== 'create' || !req.file) return
                const original = req.file.name
                req.file.name = `${Date.now()}-${original}`
                req.context.original = original
            }"
        ),
        "if args.operation != HookOperation::Create || args.req.file.is_none() {\n\
         return Some(args.args);\n}\n\
         let original = args.req.file.as_ref().map(|file| file.name.as_str())\
         .map(str::to_string);\n\
         args.change_file(|file| file.name = \
         format!(\"{}-{}\", now_ms().to_text(), original.to_text()));\n\
         args.req.context.assign(\"original\", &original);\n\
         Some(args.args)"
    );
    assert_eq!(
        body(
            "const rule = ({ args }) => {
                args.data.title = args.data.title.trim()
                return args
            }"
        ),
        "let value = args.args.data_ref().prop(\"title\").trimmed();\n\
         args.args.data_mut().assign(\"title\", value);\n\
         Some(args.args)"
    );
    assert_eq!(
        body(
            "const rule = ({ args, operation }) => {
                if (operation !== 'create') return args
                return { ...args, data: { ...args.data, isNew: true } }
            }"
        ),
        "if args.operation != HookOperation::Create {\nreturn None;\n}\n\
         let data = Document::new().with_all(args.args.data_ref()).with(\"isNew\", true);\n\
         Some(args.args.with_data_of(data))"
    );
}

#[test]
fn hooks_after_an_operation_change_its_result() {
    let body = |code: &str| port(&AFTER_OPERATION, code).unwrap().1;
    assert_eq!(
        body(
            "const rule = ({ operation, result }) => {
                if ('docs' in result) {
                    for (const doc of result.docs) doc.total = result.totalDocs
                    return { ...result, docs: result.docs.filter((doc) => doc.isOpen) }
                }
                if (operation === 'create') return { ...result, isNew: true }
                return result
            }"
        ),
        "if args.result.has_docs() {\n\
         let total_docs = args.result.total_docs();\n\
         for doc in args.result.docs_mut() {\ndoc.assign(\"total\", total_docs);\n}\n\
         let docs = list_of(args.result.docs_ref().iter()\
         .filter(|doc_2| doc_2.prop(\"isOpen\").is_truthy())\
         .cloned().collect::<Vec<_>>().into_iter().collect::<Value>());\n\
         return Some(args.result.with_docs(docs));\n}\n\
         if args.operation == HookOperation::Create {\n\
         let doc_2 = Document::new().with_all(args.result.doc_ref()).with(\"isNew\", true);\n\
         return Some(args.result.with_doc(doc_2));\n}\n\
         Some(args.result)"
    );
}

#[test]
fn search_params_grow_one_by_one() {
    assert_eq!(
        body(
            &URL,
            "const rule = ({ data }) => {
                const params = new URLSearchParams()
                Object.entries({ slug: data.slug }).forEach(([key, value]) => {
                    params.append(key, value)
                })
                return `/preview?${params.toString()}`
            }"
        ),
        "let mut params = SearchParams::default();\n\
         for item in entries(Document::new().with(\"slug\", args.data.prop(\"slug\"))).list().into_iter().flatten() {\n\
         params.append_param(item.prop(0), item.prop(1));\n}\n\
         Some(format!(\"/preview?{}\", params))"
    );
}

#[test]
fn requests_and_responses_are_read_and_written() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = (req) => {
                const { searchParams } = new URL(req.url || '')
                if (!searchParams.get('id')) {
                    return new Response(null, { status: 204 })
                }
                return Response.json(searchParams.get('id'), {
                    headers: { 'Cache-Control': 'no-store' },
                })
            }"
        ),
        "if !req.uri.query_param(\"id\").is_truthy() {\n\
         return empty_response(StatusCode::NO_CONTENT);\n}\n\
         json_response(StatusCode::OK, &req.uri.query_param(\"id\"))\
         .with_header(\"Cache-Control\", \"no-store\")"
    );
    assert_eq!(
        body(
            &AFTER_CHANGE,
            "const rule = ({ doc, req }) => {
                req.responseHeaders = req.responseHeaders || new Headers()
                req.responseHeaders.append('x-id', doc.id)
                return doc
            }"
        ),
        "add_response_header(&args.req, \"x-id\", args.doc.prop(\"id\"))?;\nOk(Some(args.doc))"
    );
    assert_eq!(
        reason(
            &ENDPOINT,
            "const rule = (req) => new Response(req.user, { status: 200 })"
        ),
        "returns a response with an unusual body"
    );
}

#[test]
fn a_transaction_changes_the_request() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { addDataAndFileToRequest, commitTransaction, initTransaction } from 'payload'
            const rule = async (req) => {
                await addDataAndFileToRequest(req)
                const isNew = await initTransaction(req)
                await req.payload.create({ collection: 'posts', data: req.data, req })
                if (isNew) await commitTransaction(req)
                return Response.json({ done: true })
            }"
        ),
        "req = read_data(&req).await?;\n\
         let is_new = init_transaction(&mut req).await?;\n\
         req.cms.create(Create::new(\"posts\", req.data.to_object()).req(&req)).await?;\n\
         if is_new {\ncommit_transaction(&mut req).await?;\n}\n\
         json_response(StatusCode::OK, &json!({ \"done\": true }))"
    );
}

#[test]
fn other_servers_are_called_and_emails_sent() {
    assert_eq!(
        body(
            &AFTER_CHANGE,
            "const rule = async ({ doc, req }) => {
                const answer = await fetch('https://a.ch', {
                    body: JSON.stringify(doc),
                    headers: { 'Content-Type': 'application/json' },
                    method: 'POST',
                })
                if (!answer.ok) throw new Error(await answer.text())
                const { url } = await answer.json()
                await req.payload.sendEmail({ to: doc.email, subject: 'Done', text: url })
            }"
        ),
        "let answer = fetch(Fetch::new(\"https://a.ch\").body(stringify(&args.doc))\
         .set(\"Content-Type\", \"application/json\").method(\"POST\")).await?;\n\
         if !answer.is_ok() {\n\
         return Err(Error::internal(answer.text()).with_name(\"Error\"));\n}\n\
         let source = answer.json()?;\n\
         args.req.cms.send_email(EmailMessage { text: source.prop(\"url\").string(), \
         ..EmailMessage::default().to(addresses(args.doc.prop(\"email\")))\
         .subject(\"Done\") }).await?;\n\
         Ok(None)"
    );
}

#[test]
fn hashes_are_written_as_hex() {
    assert_eq!(
        body(
            &DEFAULT_VALUE,
            "import crypto, { createHmac } from 'crypto'
            const rule = () => crypto.randomBytes(20).toString('hex')"
        ),
        "Value::from(random_hex(20))"
    );
    assert_eq!(
        body(
            &DEFAULT_VALUE,
            "import { createHmac } from 'node:crypto'
            const rule = ({ user }) => createHmac('sha256', 'key').update(user.id).digest('hex')"
        ),
        "Value::from(hmac_sha256_hex(\"key\", args.req.user.prop(\"id\")))"
    );
    assert_eq!(
        body(
            &DEFAULT_VALUE,
            "import { createHash } from 'crypto'
            const rule = () => createHash('md5').update('a').digest('hex')"
        ),
        "Value::from(text_of(&md5(\"a\"), \"hex\"))"
    );
    assert_eq!(
        reason(
            &DEFAULT_VALUE,
            "import { createHash } from 'crypto'
            const rule = () => createHash('sha3-256').update('a').digest('hex')"
        ),
        "calls `createHash` in an unusual way"
    );
}

#[test]
fn functions_take_other_functions() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const groupBy = (items, key) => {
                const groups = {}
                for (const item of items) (groups[key(item)] ??= []).push(item)
                return groups
            }
            const rule = ({ data }) => {
                data.groups = groupBy(data.items, (item) => item.kind ?? 'other')
                return data
            }"
        ),
        "fn group_by(items: Option<&Value>, key: impl Fn(Option<&Value>) -> Option<Value>) \
         -> Option<Value> {\n\
         let mut groups = Document::new();\n\
         for item in items.each().iter() {\n\
         let value = groups.prop(&key(Some(item)).to_text()).defined_or(json!([]));\n\
         groups.assign(&key(Some(item)).to_text(), value);\n\
         groups.append_at(&[&key(Some(item)).to_text()], item);\n}\n\
         Some(Value::from(groups))\n}\n\
         let value = group_by(args.data.prop(\"items\"), \
         |item| item.prop(\"kind\").defined_or(\"other\"));\n\
         args.data.assign(\"groups\", value);\nSome(args.data)"
    );
}

#[test]
fn a_caught_error_is_kept_in_a_variable() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "async function retry(work) {
                let lastError
                for (let attempt = 0; attempt < 3; attempt++) {
                    try {
                        return await work()
                    } catch (error) {
                        lastError = error
                    }
                }
                throw lastError
            }
            const rule = async ({ data, req }) => {
                const post = await retry(() => req.payload.findByID({ collection: 'posts', id: data.post }))
                data.title = post.title
                return data
            }"
        ),
        "async fn retry<'f>(work: impl Fn() -> BoxFuture<'f, Result<Option<Value>>> \
         + Send + Sync + 'f) -> Result<Option<Value>> {\n\
         let mut last_error: Option<Error> = None;\n\
         for _ in 0..3 {\n\
         match run_async(async {\nwork().await\n}).await {\n\
         Ok(value) => return Ok(value),\n\
         Err(error) => {\nlast_error = Some(error);\n}\n}\n}\n\
         Err(last_error.unwrap_or_else(|| Error::internal(\"undefined\")))\n}\n\
         let post = retry(|| {\nlet data = &args.data;\nlet req = &args.req;\n\
         Box::pin(async move {\n\
         Ok(req.cms.find_by_id(FindById::new(\"posts\", data.prop(\"post\").to_id()))\
         .await?.to_json())\n})\n}).await?;\n\
         args.data.assign(\"title\", post.prop(\"title\"));\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn logins_are_created_by_the_app() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { createAuthToken, generatePayloadCookie } from 'payload'
            const rule = async (req) => {
                const collection = req.payload.collections['users'].config
                const { token } = await createAuthToken({
                    collectionConfig: collection, email: req.user.email, req, user: req.user,
                })
                const cookie = generatePayloadCookie({
                    collectionAuthConfig: collection.auth,
                    cookiePrefix: req.payload.config.cookiePrefix,
                    token,
                })
                return Response.json({ ok: true }, { headers: { 'Set-Cookie': cookie } })
            }"
        ),
        "let collection = req.cms.config.collection(\"users\");\n\
         let source = create_auth_token(&req, collection, Document::new()\
         .with(\"email\", req.user.prop(\"email\")).with(\"user\", &req.user)).await?;\n\
         let cookie = payload_cookie(&req.cms, collection, source.prop(\"token\"))?;\n\
         json_response(StatusCode::OK, &json!({ \"ok\": true }))\
         .with_header(\"Set-Cookie\", &cookie)"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "import { extractJWT, getFieldsToSign, jwtSign } from 'payload'
            const rule = async (req) => {
                const { config } = req.payload.collections.users
                const fieldsToSign = getFieldsToSign({ collectionConfig: config, email: 'a', user: req.user })
                const { token } = await jwtSign({
                    fieldsToSign, secret: req.payload.secret, tokenExpiration: config.auth.tokenExpiration,
                })
                return Response.json({ old: extractJWT(req), token })
            }"
        ),
        "let source = req.cms.config.collection(\"users\");\n\
         let fields_to_sign = fields_to_sign(source, \
         Document::new().with(\"email\", \"a\").with(\"user\", &req.user))?;\n\
         let source_2 = jwt_sign(&fields_to_sign, payload_secret(&req.cms), \
         source.and_then(|own| own.auth.get()).map(|auth| auth.token_expiration));\n\
         json_response(StatusCode::OK, &Document::new().with(\"old\", extract_jwt(&req))\
         .with(\"token\", source_2.prop(\"token\")))"
    );
}

#[test]
fn uploaded_files_are_read_and_passed_on() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                if (!req.file) return new Response('No file', { status: 400 })
                const doc = await req.payload.create({
                    collection: 'media', data: { alt: req.file.name }, file: req.file,
                })
                return Response.json({ id: doc.id, text: req.file.data.toString('utf8') })
            }"
        ),
        "if req.file.is_none() {\n\
         return text_response(StatusCode::BAD_REQUEST, \"No file\");\n}\n\
         let doc = req.cms.create(Create::new(\"media\", Document::new()\
         .with(\"alt\", req.file.as_ref().map(|file| file.name.as_str())))\
         .file(req.file.clone())).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"id\", doc.prop(\"id\"))\
         .with(\"text\", text_of(&req.file.as_ref().map(|file| file.data.clone())\
         .unwrap_or_default(), \"utf8\")))"
    );
}

#[test]
fn rich_text_becomes_a_text_or_html() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "import { convertLexicalToHTMLAsync } from '@payloadcms/richtext-lexical/html-async'
            import { convertLexicalToPlaintext } from '@payloadcms/richtext-lexical/plaintext'
            const rule = async ({ data }) => {
                data.html = await convertLexicalToHTMLAsync({ data: data.content, disableContainer: true })
                data.summary = convertLexicalToPlaintext({ data: data.content })
                return data
            }"
        ),
        "let value = to_html(args.data.prop(\"content\").unwrap_or(&Value::Null), \
         HtmlOptions { disable_container: true, ..HtmlOptions::default() }).await;\n\
         args.data.assign(\"html\", value);\n\
         let value = to_plaintext(args.data.prop(\"content\").unwrap_or(&Value::Null), \
         &PlaintextConverters::default());\n\
         args.data.assign(\"summary\", value);\nOk(Some(args.data))"
    );
}

#[test]
fn a_method_of_a_missing_value_gives_nothing() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                data.name = data.name?.toString().trim() ?? ''
                data.price = data.price?.toFixed(2)
                data.isFull = data.count >= (data.places ?? Infinity)
                return data
            }"
        ),
        "let value = args.data.prop(\"name\").if_present(|value| value.to_text())\
         .trimmed().defined_or(\"\");\n\
         args.data.assign(\"name\", value);\n\
         let value = args.data.prop(\"price\")\
         .if_present(|value| to_fixed(value.to_number(), 2));\n\
         args.data.assign(\"price\", value);\n\
         let value = args.data.prop(\"count\").to_number() >= \
         (if !args.data.prop(\"places\").is_nullish() \
         { args.data.prop(\"places\").to_number() } else { f64::INFINITY });\n\
         args.data.assign(\"isFull\", value);\nSome(args.data)"
    );
}

#[test]
fn an_answer_is_read_in_then() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = async ({ data }) => {
                const place = await fetch('https://a.example').then((response) => response.json())
                data.place = place.name
                return data
            }"
        ),
        "let place = {\nlet response = fetch(Fetch::new(\"https://a.example\")).await?;\n\
         response.json()?\n};\n\
         args.data.assign(\"place\", place.prop(\"name\"));\nOk(Some(args.data))"
    );
}

#[test]
fn list_callbacks_take_an_index_and_named_functions() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const label = (item) => `${item.name}`
            const rule = ({ data }) => {
                data.tags = data.tags.filter((tag, index, all) => all.indexOf(tag) === index)
                data.names = data.items.map(label)
                return data
            }"
        ),
        "let value = args.data.prop(\"tags\").list().map(|items| items.iter().zip(0i64..)\
         .filter(|&(tag, index)| items.index_of(tag).is(index)).map(|(tag, _)| tag).cloned()\
         .collect::<Value>());\n\
         args.data.assign(\"tags\", value);\n\
         let value = args.data.prop(\"items\").list().map(|items| items.iter()\
         .map(|item| Some(Value::from(item.prop(\"name\").to_text()))).collect::<Value>());\n\
         args.data.assign(\"names\", value);\n\
         Some(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                data.items.forEach((item, index) => { item.order = index })
                return data
            }"
        ),
        "for (item, index) in objects_mut(args.data.place_at(&[\"items\"])).zip(0i64..) {\n\
         item.assign(\"order\", index);\n}\n\
         Some(args.data)"
    );
}

#[test]
fn sets_maps_and_other_properties_are_ported() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const totals = new Map()
                for (const { sku, count } of req.data.items) {
                    totals.set(sku, (totals.get(sku) || 0) + count)
                }
                const { secret, ...rest } = req.data
                return Response.json({ rest, totals: Object.fromEntries(totals) })
            }"
        ),
        "let mut totals = Map::default();\n\
         for item in req.data.prop(\"items\").each().iter() {\n\
         let value = add(totals.get(item.prop(\"sku\")).truthy_or(0), item.prop(\"count\"));\n\
         totals.set(item.prop(\"sku\"), value);\n}\n\
         let rest = without(&req.data, &[\"secret\"]);\n\
         json_response(StatusCode::OK, &Document::new().with(\"rest\", &rest)\
         .with(\"totals\", from_entries(totals.entries())))"
    );
}

#[test]
fn dates_are_changed_in_the_time_zone_of_the_server() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const due = new Date(data.start)
                due.setDate(due.getDate() + 14)
                return { ...data, due }
            }"
        ),
        "let mut due = time_of(args.data.prop(\"start\"));\n\
         due = set_date(due, [get_date(due) + 14.0]);\n\
         Some(args.data.with(\"due\", iso_date(due)))"
    );
}

#[test]
fn work_that_is_not_waited_for_goes_on_in_the_background() {
    assert_eq!(
        body(
            &AFTER_CHANGE,
            "const rule = ({ doc, req }) => {
                req.payload.update({ collection: 'stats', id: doc.stats, data: { is: 1 } })
                    .catch((error) => { console.error(error) })
                return doc
            }"
        ),
        "{\nlet doc = args.doc.clone();\nlet req = args.req.clone();\n\
         in_background(async move {\n\
         if let Err(error) = req.cms.update_by_id(UpdateById::new(\"stats\", \
         doc.prop(\"stats\").to_id(), document! { \"is\": 1 })).await {\n\
         log::error(error.to_string());\n}\nOk(())\n});\n}\n\
         Some(args.doc)"
    );
}

#[test]
fn a_variable_does_not_hide_a_helper_that_is_used_later() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const keys = Object.keys(data)
                return { keys, others: Object.keys(data.meta) }
            }"
        ),
        "let keys_2 = keys(&args.data);\n\
         Some(Document::new().with(\"keys\", &keys_2)\
         .with(\"others\", keys(args.data.prop(\"meta\"))))"
    );
}

#[test]
fn a_function_that_calls_itself_stays_one() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"const rule = ({ data }) => {
                const types = []
                const walk = (nodes) => {
                    for (const node of nodes ?? []) {
                        types.push(node.type)
                        if (node.children) walk(node.children)
                    }
                }
                walk(data.content.children)
                return { ...data, types }
            }"#
        ),
        r#"fn walk(types: &mut Option<Value>, nodes: Option<&Value>) {
for node in nodes.defined_or(json!([])).each().iter() {
types.append(node.prop("type"));
if node.prop("children").is_truthy() {
walk(types, node.prop("children"));
}
}
}
let mut types: Option<Value> = Some(json!([]));
walk(&mut types, args.data.prop("content").prop("children"));
Some(args.data.with("types", &types))"#
    );
}

#[test]
fn a_function_that_calls_itself_can_wait() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"const pathOf = async (id, req) => {
                const page = await req.payload.findByID({ collection: 'pages', id, req })
                if (!page.parent) return page.slug
                return `${await pathOf(page.parent, req)}/${page.slug}`
            }
            const rule = async ({ data, req }) => {
                data.path = await pathOf(data.parent, req)
                return data
            }"#
        ),
        r#"fn path_of<'f>(id: Option<&'f Value>, req: &'f Req) -> BoxFuture<'f, Result<Option<Value>>> {
Box::pin(async move {
let page = req.cms.find_by_id(FindById::new("pages", id.to_id()).req(req)).await?;
if !page.prop("parent").is_truthy() {
return Ok(page.prop("slug").cloned());
}
Ok(Some(Value::from(format!("{}/{}", path_of(page.prop("parent"), req).await?.to_text(), page.prop("slug").to_text()))))
})
}
let value = path_of(args.data.prop("parent"), &args.req).await?;
args.data.assign("path", value);
Ok(Some(args.data))"#
    );
}

#[test]
fn loops_leave_and_go_on_like_in_javascript() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"const rule = ({ data }) => {
                const queue = [data.root]
                let found = 0
                rows: while (queue.length) {
                    const node = queue.shift()
                    for (const tag of node.tags) {
                        if (tag === 'skip') continue rows
                        found += 1
                    }
                    queue.push(...node.children)
                }
                for (let at = data.lines.length - 1; at >= 0; at--) {
                    if (!data.lines[at].text) data.lines.splice(at, 1)
                }
                return { ...data, found }
            }"#
        ),
        r#"let mut queue: Option<Value> = Some(json!([args.data.prop("root").cloned()]));
let mut found: Option<Value> = Some(json!(0));
'rows: while queue.length().is_truthy() {
let node = queue.take_first();
for tag in node.prop("tags").each().iter() {
if tag.is("skip") {
continue 'rows;
}
found = Some(add(&found, 1));
}
queue.append_all(node.prop("children"));
}
for at in (0..=(args.data.prop("lines").length().to_number() - 1.0).max(-1.0) as i64).rev() {
if !args.data.prop("lines").prop(at).prop("text").is_truthy() {
args.data.splice_at(&["lines"], at, 1, Value::Null);
}
}
Some(args.data.with("found", &found))"#
    );
}

#[test]
fn lists_and_objects_are_changed_in_place() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"const rule = ({ data }) => {
                const omit = (value, ...keys) =>
                    Object.fromEntries(Object.entries(value).filter(([key]) => !keys.includes(key)))
                let [low, high] = data.range
                if (low > high) {
                    [low, high] = [high, low]
                }
                delete data.meta.draft
                data.last = data.tags.pop()
                data.tags.sort()
                return { ...data, low, high, user: omit(data.user, 'password', 'salt') }
            }"#
        ),
        r#"let mut low: Option<Value> = args.data.prop("range").prop(0).cloned();
let mut high: Option<Value> = args.data.prop("range").prop(1).cloned();
if low.is_above(&high) {
let value = high.clone();
let value_2 = low.clone();
low = value;
high = value_2;
}
args.data.assign_at(&["meta", "draft"], None::<Value>);
let value_3 = args.data.take_last_at(&["tags"]);
args.data.assign("last", value_3);
args.data.rearrange_at(&["tags"], |list| list.sorted_as_texts());
Some(args.data.clone().with("low", &low).with("high", &high).with("user", run(|| {
let others = join_lists([Some(json!(["password"])), Some(json!(["salt"]))]);
Some(Value::from(from_entries(entries(args.data.prop("user")).list().map(|items| items.iter().filter(|item| !others.includes(item.prop(0))).cloned().collect::<Value>()))))
})))"#
    );
}

#[test]
fn the_last_steps_run_after_an_error_too() {
    assert_eq!(
        body(
            &AFTER_CHANGE,
            r#"const rule = async ({ doc, req }) => {
                const lock = await req.payload.create({ collection: 'locks', data: { doc: doc.id }, req })
                try {
                    for (const id of doc.orders) {
                        if (!id) continue
                        await req.payload.update({ collection: 'orders', id, data: { done: true }, req })
                    }
                } finally {
                    await req.payload.delete({ collection: 'locks', id: lock.id, req })
                }
                return doc
            }"#
        ),
        r#"let lock = args.req.cms.create(Create::new("locks", Document::new().with("doc", args.doc.prop("id"))).req(&args.req)).await?;
let result = run_async(async {
for id in args.doc.prop("orders").each().iter() {
if !id.is_truthy() {
continue;
}
args.req.cms.update_by_id(UpdateById::new("orders", id.to_id(), document! { "done": true }).req(&args.req)).await?;
}
Ok(())
}).await;
args.req.cms.delete_by_id(DeleteById::new("locks", lock.prop("id").to_id()).req(&args.req)).await?;
result?;
Ok(Some(args.doc))"#
    );
}

#[test]
fn own_error_classes_keep_their_name_and_status() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"import { APIError, NotFound } from "payload"
            class LimitError extends Error {
                status: number
                constructor(limit, options) {
                    super(`At most ${limit}`)
                    this.name = 'LimitError'
                    this.status = options?.status ?? 409
                }
            }
            const rule = async ({ data, req }) => {
                if (data.tags.length > data.limit) throw new LimitError(data.limit)
                try {
                    await req.payload.findByID({ collection: 'pages', id: data.page, req })
                } catch (error) {
                    if (error instanceof NotFound) throw new APIError('No page', data.isOld ? 410 : 404)
                    throw error
                }
                return data
            }"#
        ),
        r#"if args.data.prop("tags").length().is_above(args.data.prop("limit")) {
return Err(Error::api(format!("At most {}", args.data.prop("limit").to_text()), StatusCode::CONFLICT).with_name("LimitError"));
}
if let Err(error) = run_async(async {
args.req.cms.find_by_id(FindById::new("pages", args.data.prop("page").to_id()).req(&args.req)).await?;
Ok(())
}).await {
if error.is("NotFound") {
return Err(Error::api("No page", status_code(if args.data.prop("isOld").is_truthy() { Some(json!(410)) } else { Some(json!(404)) })?));
}
return Err(error);
}
Ok(Some(args.data))"#
    );
}

#[test]
fn lists_of_invalid_fields_are_collected_first() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            r#"const rule = ({ data, req }) => {
                const errors = []
                if (!data.start) errors.push({ message: 'Required', path: 'start' })
                if (data.end < data.start) errors.push({ message: 'Too early', path: 'end' })
                if (errors.length) throw new ValidationError({ errors }, req.t)
                return data
            }"#
        ),
        r#"let mut errors: Option<Value> = Some(json!([]));
if !args.data.prop("start").is_truthy() {
errors.append(json!({ "message": "Required", "path": "start" }));
}
if args.data.prop("end").is_below(args.data.prop("start")) {
errors.append(json!({ "message": "Too early", "path": "end" }));
}
if errors.length().is_truthy() {
return Err(Error::validation(&args.req.i18n, None, None, field_errors(&errors)));
}
Ok(Some(args.data))"#
    );
}

#[test]
fn addresses_are_checked_and_changed() {
    assert_eq!(
        body(
            &ENDPOINT,
            r#"const rule = async (req) => {
                const target = new URL(req.query.to, 'https://example.com/shop/')
                if (target.hostname !== 'example.com') return Response.redirect('https://example.com', 302)
                target.searchParams.set('from', 'mail')
                target.hash = ''
                return Response.redirect(target.toString(), 302)
            }"#
        ),
        r#"let mut target = Url::based(req.query.prop("to"), "https://example.com/shop/")?;
if target.hostname() != "example.com" {
return empty_response(StatusCode::FOUND).with_header("Location", "https://example.com");
}
target.set_param("from", "mail");
target.set_hash("");
empty_response(StatusCode::FOUND).with_header("Location", target.to_string())"#
    );
}

#[test]
fn calls_that_may_fail_are_all_waited_for() {
    assert_eq!(
        body(
            &AFTER_CHANGE,
            r#"const rule = async ({ doc, req }) => {
                const results = await Promise.allSettled(doc.urls.map(async (url) => {
                    const answer = await fetch(url)
                    return answer.status
                }))
                const failed = results.filter(({ status }) => status === 'rejected').length
                if (failed) req.payload.logger.warn(`${failed} calls failed`)
                return doc
            }"#
        ),
        r#"let results = {
let mut items = Vec::new();
for url in args.doc.prop("urls").list().into_iter().flatten() {
items.push(settled(run_async(async {
let answer = fetch(Fetch::new(url)).await?;
Ok(Some(Value::from(answer.status)))
}).await));
}
Value::Array(items)
};
let failed = results.list().map(|items| items.iter().filter(|item| item.prop("status").is("rejected")).cloned().collect::<Value>()).length();
if failed.is_truthy() {
log::warn(format!("{} calls failed", failed.to_text()));
}
Ok(Some(args.doc))"#
    );
}

#[test]
fn random_texts_and_statuses_that_depend_on_a_condition() {
    assert_eq!(
        body(
            &ENDPOINT,
            r#"const rule = async (req) => {
                const code = Math.random().toString(36).slice(2, 8)
                return Response.json({ code }, { status: req.user ? 200 : 403 })
            }"#
        ),
        r#"let code = in_radix(random(), 36).slice(2, 8);
json_response(if req.user.is_some() { StatusCode::OK } else { StatusCode::FORBIDDEN }, &Document::new().with("code", &code))"#
    );
}

#[test]
fn common_packages_have_counterparts() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "import { addDays, format, isBefore, isValid, parseISO } from 'date-fns'
            import { de } from 'date-fns/locale'
            const rule = ({ data }) => {
                const start = parseISO(data.start)
                if (!isValid(start) || isBefore(start, new Date())) return data
                data.label = format(addDays(start, 7), 'PPP', { locale: de })
                return data
            }"
        ),
        r#"let start = date_fns::parse_iso(args.data.prop("start"));
if start.is_nan() || start < now_ms() {
return Ok(Some(args.data));
}
args.data.assign("label", date_fns::format_in(date_fns::add_days(start, 7.0), "PPP", "de")?);
Ok(Some(args.data))"#
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "import slugify from 'slugify'
            import _ from 'lodash'
            import isEqual from 'lodash/isEqual'
            const rule = ({ data, originalDoc }) => {
                if (isEqual(data.tags, originalDoc?.tags)) return data
                data.slug = slugify(data.title, { lower: true, strict: true })
                data.city = _.get(data, 'address.city', 'none')
                data.people = _.uniqBy(data.people, (person) => person.id)
                return data
            }"
        ),
        r#"if lodash::is_equal(args.data.prop("tags"), args.original_doc.prop("tags")) {
return Ok(Some(args.data));
}
let value = Slug::new().lower().strict().of(args.data.prop("title"))?;
args.data.assign("slug", value);
let value = args.data.prop("address").prop("city").given_or("none");
args.data.assign("city", value);
let value = lodash::uniq_by(args.data.prop("people"), "id");
args.data.assign("people", value);
Ok(Some(args.data))"#
    );
    assert_eq!(
        reason(
            &FIELD_HOOK,
            "import { formatDistance } from 'date-fns'
            const rule = ({ value }) => formatDistance(new Date(value), new Date())"
        ),
        "calls `formatDistance` of a package"
    );
}

#[test]
fn a_call_that_can_fail_leaves_the_list_callback() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => value?.map((text) => JSON.parse(text))"
        ),
        "Ok(if args.value.is_nullish() { None } else { Some({\n\
         let mut items = Vec::new();\n\
         for text in args.value.list().into_iter().flatten() {\n\
         items.push(parse_json(text)?);\n\
         }\n\
         Value::Array(items)\n\
         }) })"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => value.filter((text) => JSON.parse(text).ok)"
        ),
        "args.value.try_filter(|text, _| Ok(parse_json(text)?.prop(\"ok\").is_truthy()))"
    );
}

#[test]
fn forms_and_files_are_read_and_stored() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const form = await req.formData()
                const file = form.get('file')
                if (!(file instanceof File)) return new Response('no file', { status: 400 })
                const data = Buffer.from(await file.arrayBuffer())
                const doc = await req.payload.create({
                    collection: 'media',
                    data: { alt: form.get('alt') },
                    file: { data, mimetype: file.type, name: file.name, size: file.size },
                })
                return Response.json({ id: doc.id, tags: form.getAll('tags') })
            }"
        ),
        r#"let form = read_form(&req).await?;
let file = form.entry("file");
if !file.is_file() {
return text_response(StatusCode::BAD_REQUEST, "no file");
}
let data = file.bytes()?;
let doc = req.cms.create(Create::new("media", Document::new().with("alt", form.entry("alt"))).file(File { data: data.clone(), mimetype: file.prop("type").to_text(), name: file.prop("name").to_text(), size: file.prop("size").to_number() as u64, ..File::default() })).await?;
json_response(StatusCode::OK, &Document::new().with("id", doc.prop("id")).with("tags", form.all("tags")))"#
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const answer = await fetch('https://a.ch/a.pdf')
                return new Response(await answer.arrayBuffer(), {
                    headers: { 'Content-Type': 'application/pdf' },
                })
            }"
        ),
        r#"let answer = fetch(Fetch::new("https://a.ch/a.pdf")).await?;
bytes_response(StatusCode::OK, answer.bytes()).with_header("Content-Type", "application/pdf")"#
    );
}

#[test]
fn signatures_and_logins_are_checked() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { createHmac, timingSafeEqual } from 'crypto'
            const rule = async (req) => {
                const { user } = await req.payload.auth({ headers: req.headers })
                const own = createHmac('sha256', 'key').update(await req.text()).digest('base64')
                const given = req.headers.get('x-signature') ?? ''
                const isSame = timingSafeEqual(Buffer.from(own), Buffer.from(given))
                return Response.json({ isSame, user })
            }"
        ),
        r#"let source = req.cms.auth(None, Authenticate { headers: req.headers.clone(), ..Authenticate::default() }).await?;
let own = text_of(&hmac_sha256("key", read_text(&req).await?), "base64");
let given = req.headers.header("x-signature").defined_or("");
let is_same = is_same_secret(&own, &given);
json_response(StatusCode::OK, &Document::new().with("isSame", is_same).with("user", &source.user))"#
    );
}

#[test]
fn numbers_and_dates_are_written_for_a_country() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data, req }) => {
                const price = new Intl.NumberFormat('de-CH', {
                    style: 'currency',
                    currency: data.currency ?? 'CHF',
                    minimumFractionDigits: 0,
                })
                data.label = `${price.format(data.price)} (${data.count.toLocaleString()})`
                data.day = new Date(data.date).toLocaleDateString(req.locale, { month: 'long' })
                data.time = new Date(data.date).toLocaleTimeString('en-US')
                data.both = new Date(data.date).toLocaleString('fr', { timeZone: 'Europe/Paris' })
                return data
            }"
        ),
        r#"let price = NumberFormat::new("de-CH").currency(args.data.prop("currency").defined_or("CHF")).min_digits(0);
let value = format!("{} ({})", price.format(args.data.prop("price")), NumberFormat::default().shown(args.data.prop("count")));
args.data.assign("label", value);
let value = DateFormat::new(&args.req.locale).month("long").format(time_of(args.data.prop("date")));
args.data.assign("day", value);
let value = DateFormat::new("en-US").with_time().format(time_of(args.data.prop("date")));
args.data.assign("time", value);
let value = DateFormat::new("fr").with_date().with_time().time_zone("Europe/Paris").format(time_of(args.data.prop("date")));
args.data.assign("both", value);
Some(args.data)"#
    );
    for (source, expected) in [
        (
            "value.toLocaleString('en', { notation: 'compact' })",
            "writes numbers with `notation`",
        ),
        (
            "value.toLocaleString('de', { style: 'currency', currency: 'Taler' })",
            "writes prices in the currency `Taler`",
        ),
        (
            "new Date(value).toLocaleString('de', { timeZone: 'Bern' })",
            "writes a date in the time zone `Bern`",
        ),
        (
            "new Date(value).toLocaleDateString('fa')",
            "writes for the language `fa`",
        ),
        (
            "new Date(value).toLocaleDateString('de', { weekday: 'long', dateStyle: 'short' })",
            "writes a date with options that do not go together",
        ),
    ] {
        let source = format!("const rule = ({{ value }}) => {source}");
        assert_eq!(reason(&FIELD_HOOK, &source), expected);
    }
}

#[test]
fn bits_and_codes_of_letters_are_ported() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => {
                let hash = 7
                for (let at = 0; at < value.length; at++) {
                    hash = (hash << 5) ^ value.charCodeAt(at)
                    hash |= 0
                }
                return String.fromCharCode(65 + (hash >>> 28)) + Math.sign(hash)
            }"
        ),
        r#"let mut hash: Option<Value> = Some(json!(7));
for at in 0..args.value.length().to_number().ceil() as i64 {
hash = f64::from(to_int32(f64::from(to_int32(&hash).wrapping_shl(5))) ^ to_int32(args.value.char_code_at(at))).to_json();
hash = f64::from(to_int32(&hash)).to_json();
}
Some(Value::from(format!("{}{}", letters_of([65.0 + f64::from((to_int32(&hash) as u32).wrapping_shr(28))]), sign(hash.to_number()).to_text())))"#
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => JSON.stringify(value, null, 2).trimEnd()"
        ),
        "stringify_with(&args.value, 2).trimmed_end().to_json()"
    );
}

#[test]
fn environment_variables_are_read_while_the_server_runs() {
    assert_eq!(
        body(
            &DEFAULT_VALUE,
            "const { STAGE = 'test' } = process.env
            const isOn = (name: string) => ['1', 'true'].includes(process.env[name] ?? '')
            const rule = () => {
                if (process.env.NODE_ENV === 'production' && isOn('LIVE')) return process.env.SITE
                return process.env.NODE_ENV !== 'test' ? STAGE : 'none'
            }"
        ),
        "if node_env() == \"production\" && [\"1\", \"true\"].iter()\
         .any(|item| env::var(\"LIVE\").ok().defined_or(\"\").is(item)) {\n\
         return env::var(\"SITE\").ok().to_json().unwrap_or_default();\n}\n\
         if node_env() != \"test\" { env::var(\"STAGE\").ok().given_or(\"test\").unwrap_or_default() } \
         else { Value::from(\"none\") }"
    );
}

#[test]
fn values_kept_in_memory_are_locked() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "let count = 0
            const rule = ({ data }) => { count += 1; data.number = count; return data }"
        ),
        "let mut count = lock_count();\n*count = Some(add(&*count, 1));\n\
         args.data.assign(\"number\", &*count);\nSome(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const hits = new Map()
            const isLimited = (name: string): boolean => {
                const count = (hits.get(name) ?? 0) + 1
                hits.set(name, count)
                return count > 5
            }
            const rule = ({ data }) => {
                if (isLimited(data.name)) throw new APIError('Too many', 429)
                return data
            }"
        ),
        "fn is_limited(hits: &mut Map, name: Option<&Value>) -> bool {\n\
         let count = add(hits.get(name).defined_or(0), 1);\nhits.set(name, &count);\n\
         count.to_number() > 5.0\n}\nlet mut hits = lock_hits();\n\
         if is_limited(&mut hits, args.data.prop(\"name\")) {\n\
         return Err(Error::api(\"Too many\", StatusCode::TOO_MANY_REQUESTS));\n}\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn values_kept_in_memory_are_free_while_a_function_waits() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const cache = new Map()
            const load = async (id, req) => {
                if (cache.has(id)) return cache.get(id)
                const page = await req.payload.findByID({ collection: 'pages', id, req })
                cache.set(id, page)
                return page
            }
            const rule = async ({ data, req }) => {
                data.page = await load(data.pageId, req)
                return data
            }"
        ),
        "async fn load(id: Option<&Value>, req: &Req) -> Result<Option<Value>> {\n\
         let cache = lock_cache();\nif cache.contains(id) {\n\
         return Ok(cache.get(id).cloned());\n}\ndrop(cache);\n\
         let page = req.cms.find_by_id(FindById::new(\"pages\", id.to_id()).req(req)).await?;\n\
         let mut cache = lock_cache();\ncache.set(id, &page);\nOk(page.to_json())\n}\n\
         let value = load(args.data.prop(\"pageId\"), &args.req).await?;\n\
         args.data.assign(\"page\", value);\nOk(Some(args.data))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "let isRunning = false
            const rule = async ({ data, req }) => {
                if (!isRunning) {
                    isRunning = true
                    try {
                        await req.payload.delete({ collection: 'logs', id: 1, req })
                    } finally {
                        isRunning = false
                    }
                }
                return data
            }"
        ),
        "let mut is_running = lock_is_running();\nif !is_running.is_truthy() {\n\
         *is_running = Some(Value::from(true));\ndrop(is_running);\n\
         let result = run_async(async {\n\
         args.req.cms.delete_by_id(DeleteById::new(\"logs\", 1_i64).req(&args.req)).await?;\n\
         Ok(())\n}).await;\nlet mut is_running = lock_is_running();\n\
         *is_running = Some(Value::from(false));\nresult?;\n}\nOk(Some(args.data))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "let settings
            const rule = async ({ data, req }) => {
                settings ??= await req.payload.findGlobal({ slug: 'shop', req })
                data.title = settings.title
                return data
            }"
        ),
        "let settings_now = lock_settings().clone();\n\
         let value = match settings_now {\nvalue if !value.is_nullish() => {\nvalue\n}\n_ => {\n\
         args.req.cms.find_global(FindGlobal::new(\"shop\").req(&args.req)).await?.to_json()\n}\n};\n\
         let mut settings = lock_settings();\n*settings = value;\n\
         args.data.assign(\"title\", settings.prop(\"title\"));\nOk(Some(args.data))"
    );
}

#[test]
fn a_value_that_changes_while_it_is_used_is_left() {
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "let count = 0
            const rule = async ({ data, req }) => {
                const { totalDocs } = await req.payload.count({ collection: 'pages', req })
                count++
                data.total = (await req.payload.count({ collection: 'logs', req })).totalDocs + count
                return data
            }"
        ),
        "waits while it uses `count`, which changes"
    );
}

#[test]
fn the_other_side_is_only_computed_when_it_is_needed() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = async ({ data, req }) => {
                data.log = data.log || (await req.payload.create({ collection: 'logs', data: {}, req }))
                return data
            }"
        ),
        "let value = match args.data.prop(\"log\").cloned() {\n\
         value if value.is_truthy() => value,\n\
         _ => Some(Value::from(args.req.cms.create(Create::new(\"logs\", Document::new())\
         .req(&args.req)).await?)),\n};\nargs.data.assign(\"log\", value);\nOk(Some(args.data))"
    );
}

#[test]
fn a_function_can_return_inside_of_try() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                try {
                    if (!data.json) return data
                    data.value = JSON.parse(data.json)
                } catch {
                    data.value = null
                }
                data.isRead = true
                return data
            }"
        ),
        "match run(|| -> Result<_> {\nif !args.data.prop(\"json\").is_truthy() {\n\
         return Ok(Some(Some(args.data.clone())));\n}\n\
         let value = parse_json(args.data.prop(\"json\"))?;\n\
         args.data.assign(\"value\", value);\nOk(None)\n}) {\n\
         Ok(Some(value)) => return value,\nOk(None) => {}\nErr(_) => {\n\
         args.data.assign(\"value\", Value::Null);\n}\n}\n\
         args.data.assign(\"isRead\", true);\nSome(args.data)"
    );
}

#[test]
fn a_value_that_was_stored_is_changed_in_its_new_place() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const meta = {}
                data.meta = meta
                meta.title = 'x'
                const row = { a: 1 }
                data.rows.push({ row })
                row.b = 2
                return data
            }"
        ),
        "let meta = Document::new();\nargs.data.assign(\"meta\", &meta);\n\
         args.data.assign_at(&[\"meta\", \"title\"], \"x\");\n\
         let row = document! { \"a\": 1 };\n\
         let row_at = args.data.prop(\"rows\").length().unwrap_or_default();\n\
         args.data.append_at(&[\"rows\"], Document::new().with(\"row\", &row));\n\
         args.data.assign_at(&[\"rows\", &row_at.to_string(), \"row\", \"b\"], 2);\n\
         Some(args.data)"
    );
}

#[test]
fn an_entry_that_is_kept_in_a_map_is_changed_there() {
    let found = "let mut entries = lock_entries();\n\
         if !entries.get(args.data.prop(\"name\")).is_truthy() {\n\
         entries.set(args.data.prop(\"name\"), json!({ \"count\": 0 }));\n}\n\
         let value = add(entries.get(args.data.prop(\"name\")).prop(\"count\"), 1);\n\
         entries.get_mut(args.data.prop(\"name\")).assign(\"count\", value);\nSome(args.data)";
    let hook = |steps: &str| {
        format!(
            "const entries = new Map()
            const rule = ({{ data }}) => {{
                {steps}
                return data
            }}"
        )
    };
    let store = |steps: &str| {
        hook(&format!(
            "let entry = entries.get(data.name)
            if (!entry) {{ {steps} }}
            entry.count++"
        ))
    };
    let ways = [
        "entry = { count: 0 }; entries.set(data.name, entry)",
        "entry = { count: 0 }\nentries.set(data.name, entry)",
    ];
    for way in ways {
        assert_eq!(body(&BEFORE_CHANGE, &store(way)), found);
    }
    assert_eq!(
        reason(&BEFORE_CHANGE, &store("entry = { count: 0 }")),
        "uses `entries`"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            &hook("const entry = { count: 0 }\nentries.set(data.name, entry)\nentry.count++")
        ),
        "let entry = document! { \"count\": 0 };\nlet mut entries = lock_entries();\n\
         entries.set(args.data.prop(\"name\"), &entry);\n\
         let value = add(entries.get(args.data.prop(\"name\")).prop(\"count\"), 1);\n\
         entries.get_mut(args.data.prop(\"name\")).assign(\"count\", value);\nSome(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            &hook(
                "const names = entries.get(data.name) ?? []
                names.push(data.id)
                entries.set(data.name, names)"
            )
        ),
        "let mut entries = lock_entries();\n\
         let mut names: Option<Value> = \
         entries.get(args.data.prop(\"name\")).defined_or(json!([]));\n\
         names.append(args.data.prop(\"id\"));\n\
         entries.set(args.data.prop(\"name\"), &names);\nSome(args.data)"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            &hook(
                "const names = entries.get(data.name) ?? []
                names.push(data.id)
                if (names.length > 3) return data
                entries.set(data.name, names)"
            )
        ),
        KEPT
    );
}

#[test]
fn timers_can_be_stopped() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "let timer
            const rule = ({ data }) => {
                clearTimeout(timer)
                timer = setTimeout(() => { console.log(data.name) }, 500)
                timer.unref()
                return data
            }"
        ),
        "let mut timer = lock_timer();\nclear_timer(&*timer);\n\
         *timer = Some(Value::from({\nlet data = args.data.clone();\n\
         set_timeout(500, async move {\nlog::info(data.prop(\"name\"));\nOk(())\n})\n}));\n\
         Some(args.data)"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                setInterval(() => { data.count += 1; console.log(data.count) }, 500)
            }"
        ),
        "keeps a value between the runs of `setInterval`"
    );
}

#[test]
fn plugin_tools_prompts_and_resources_answer() {
    assert_eq!(
        body(
            &TOOL,
            "const rule = async ({ input, req }) => {
                const found = await req.payload.findByID({ id: input.id, collection: 'posts', req })
                return {
                    content: [{ type: 'text', text: `Found ${found.title}` }],
                    structuredContent: { id: found.id },
                }
            }"
        ),
        "let found = args.req.cms.find_by_id(FindById::new(\"posts\", \
         args.input.prop(\"id\").to_id()).req(&args.req)).await?;\n\
         Ok(ToolResponse::text(format!(\"Found {}\", \
         found.prop(\"title\").to_text())).structured_content(Some(Value::from(Document::new().with(\"id\", found.prop(\"id\"))))))"
    );
    assert_eq!(
        body(
            &TOOL,
            "const rule = ({ input }) => ({
                content: input.parts.map((text) => ({ type: 'text', text })),
                isError: true,
            })"
        ),
        "ToolResponse { content: list_of(args.input.prop(\"parts\").list().map(|items| \
         items.iter().map(|text| Some(Value::from(Document::new().with(\"type\", \
         \"text\").with(\"text\", text)))).collect::<Value>())), \
         ..ToolResponse::default() }.is_error(true)"
    );
    assert_eq!(
        body(
            &PROMPT,
            "const rule = ({ input }) => ({
                messages: [{ role: 'user', content: { type: 'text', text: `Say ${input.message}` } }],
            })"
        ),
        "PromptResponse::new().user(format!(\"Say {}\", \
         args.input.prop(\"message\").to_text()))"
    );
    assert_eq!(
        body(
            &RESOURCE,
            "const rule = ({ uri }) => ({ contents: [{ text: 'Item', uri: uri.href }] })"
        ),
        "ResourceResponse::text(args.uri, \"Item\")"
    );
    assert_eq!(
        body(
            &RESPONSE,
            "const rule = (response, doc) => {
                response.content.push({ type: 'text', text: 'Done' })
                response.content.push(...doc.notes)
                return response
            }"
        ),
        "args.response.content.push(json!({ \"type\": \"text\", \"text\": \"Done\" \
         }));\n\
         args.response.content.extend(list_of(args.doc.prop(\"notes\")));\n\
         args.response"
    );
}

#[test]
fn stripe_is_called_with_the_client_of_the_plugin_or_an_own_one() {
    assert_eq!(
        body(
            &STRIPE_WEBHOOK,
            "const rule = async ({ event, payload, stripe }) => {
                const customer = await stripe.customers.retrieve(event.data.object.customer)
                await payload.create({ collection: 'customers', data: { email: customer.email } })
            }"
        ),
        "let customer = args.stripe.call(\"customers.retrieve\", \
         [args.event.prop(\"data\").prop(\"object\").prop(\"customer\").cloned().unwrap_or_default()]).await?;\n\
         args.req.cms.create(Create::new(\"customers\", \
         Document::new().with(\"email\", customer.prop(\"email\")))).await?;\n\
         Ok(())"
    );
    assert_eq!(
        body(
            &STRIPE_WEBHOOK,
            "import Stripe from 'stripe'
            const client = new Stripe(process.env.STRIPE_KEY)
            const rule = async ({ event }) => {
                await client.subscriptions.cancel(event.data.object.id)
            }"
        ),
        "Stripe::new(&env::var(\"STRIPE_KEY\").ok().to_text()).call(\"subscriptions.cancel\", [args.event.prop(\"data\").prop(\"object\").prop(\"id\").cloned().unwrap_or_default()]).await?;\n\
         Ok(())"
    );
}

#[test]
fn rows_limits_and_fields_of_exports_are_changed() {
    assert_eq!(
        body(
            &CHANGE_EXPORT,
            "const rule = ({ data, exportDoc }) =>
                data.map((row) => ({ ...row, batch: exportDoc.batch }))"
        ),
        "list_of(args.data.iter().map(|row| \
         Some(Value::from(Document::new().with_all(row).with(\"batch\", \
         args.export_doc.prop(\"batch\"))))).collect::<Value>())"
    );
    assert_eq!(
        body(&LIMIT, "const rule = ({ req }) => req.user?.limit || 5"),
        "args.req.user.prop(\"limit\").truthy_or(5).to_number() as i64"
    );
    assert_eq!(
        body(
            &BEFORE_EXPORT,
            "const rule = ({ columnName, siblingData, value }) => {
                siblingData[`${columnName}_name`] = value.name
                return undefined
            }"
        ),
        "args.sibling_data.assign(&format!(\"{}_name\", args.column_name), \
         args.value.prop(\"name\"));\n\
         None"
    );
}

#[test]
fn tenants_and_their_id_types_are_found() {
    assert_eq!(
        body(
            &ACCESS,
            "import { getTenantFromCookie, getUserTenantIDs } from '@payloadcms/plugin-multi-tenant/utilities'
            const rule = ({ req }) => {
                const tenant = getTenantFromCookie(req.headers, req.payload.db.defaultIDType)
                return getUserTenantIDs(req.user).includes(tenant)
            }"
        ),
        "let tenant = get_tenant_from_cookie(&args.req.headers, \
         args.req.cms.db.default_id_type());\n\
         json!(get_user_tenant_ids(args.req.user.as_ref(), \
         &Tenancy::new())).includes(&tenant)"
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req }) => {
                const kind = req.payload.collections['posts']?.customIDType ?? req.payload.db.defaultIDType
                return kind === 'number'
            }"
        ),
        "let kind = args.req.cms.config.collection(\"posts\").and_then(|own| \
         own.custom_id_type).unwrap_or_else(|| args.req.cms.db.default_id_type());\n\
         kind == IdType::Number"
    );
}

#[test]
fn access_results_and_filters_are_computed() {
    assert_eq!(
        body(
            &ACCESS_RESULT,
            "const rule = ({ accessKey, accessResult }) => {
                if (accessResult && typeof accessResult === 'object' && accessKey === 'read') {
                    return { or: [accessResult, { isPublic: { equals: true } }] }
                }
                return accessResult
            }"
        ),
        "if !args.access_result.is_denied() && matches!(args.access_result, \
         Access::Where(_)) && args.access_key == \"read\" {\n\
         return \
         Access::Where(Where::any_of([Where::from(access_value(&args.access_result)), \
         field(\"isPublic\").equals(true)]));\n\
         }\n\
         args.access_result"
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req }) => {
                const conditions = []
                if (req.user) conditions.push({ author: { equals: req.user.id } })
                if (conditions.length) return { or: conditions }
                return false
            }"
        ),
        "let mut conditions: Option<Value> = Some(json!([]));\n\
         if args.req.user.is_some() {\n\
         conditions.append(Document::new().with(\"author\", \
         Document::new().with(\"equals\", \
         args.req.user.prop(\"id\").or_null())));\n\
         }\n\
         if conditions.length().is_truthy() {\n\
         return Access::Where(Where::from(Document::new().with(\"or\", \
         &conditions)));\n\
         }\n\
         Access::Deny"
    );
    assert_eq!(
        body(
            &ACCESS,
            "const rule = ({ req }) => {
                const own = { author: { equals: req.user.id } }
                return { ...own, isPublic: { equals: true } }
            }"
        ),
        "let own = Document::new().with(\"author\", Document::new().with(\"equals\", \
         args.req.user.prop(\"id\").or_null()));\n\
         Access::Where(Where::from(own.with(\"isPublic\", json!({ \"equals\": true \
         }))))"
    );
}

#[test]
fn a_copied_document_can_be_used_again() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const copy = { ...data, name: 'other' }
                const parts = []
                for (const tag of data.tags) {
                    const part = { ...copy, tag }
                    parts.push(part.name)
                }
                if (data.vat) return { ...data, parts }
                return { ...data, parts, name: copy.name }
            }"
        ),
        "let copy = args.data.clone().with(\"name\", \"other\");\n\
         let mut parts: Option<Value> = Some(json!([]));\n\
         for tag in args.data.prop(\"tags\").each().iter() {\n\
         let part = copy.clone().with(\"tag\", tag);\n\
         parts.append(part.prop(\"name\"));\n}\n\
         if args.data.prop(\"vat\").is_truthy() {\n\
         return Some(args.data.clone().with(\"parts\", &parts));\n}\n\
         Some(args.data.clone().with(\"parts\", &parts).with(\"name\", copy.prop(\"name\")))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                new Error('never thrown')
                const copy = { ...data, name: 'other' }
                return { both: [{ ...copy }, { ...copy, vat: 1 }] }
            }"
        ),
        "let copy = args.data.with(\"name\", \"other\");\n\
         Some(Document::new().with(\"both\", json!([Some(Value::from(copy.clone())), \
         Some(Value::from(copy.clone().with(\"vat\", 1)))])))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                if (data.old) {
                    return { ...data, isNew: false }
                } else {
                    return { ...data, isNew: true }
                }
            }"
        ),
        "if args.data.prop(\"old\").is_truthy() {\n\
         Some(args.data.with(\"isNew\", false))\n} else {\n\
         Some(args.data.with(\"isNew\", true))\n}"
    );
}

#[test]
fn a_list_inside_of_a_copied_object_is_still_shared() {
    let rule = |copy: &str| {
        format!(
            "const rule = ({{ data }}) => {{
                const copy = {copy}
                const items = copy.items || []
                items.push('new')
                return {{ ...data, count: items.length }}
            }}"
        )
    };
    assert_eq!(reason(&BEFORE_CHANGE, &rule("{ ...data }")), KEPT);
    assert_eq!(
        body(&BEFORE_CHANGE, &rule("structuredClone(data)")),
        "let copy = args.data.clone();\n\
         let mut items: Option<Value> = copy.prop(\"items\").truthy_or(json!([]));\n\
         items.append(\"new\");\n\
         Some(args.data.with(\"count\", items.length()))"
    );
}

#[test]
fn lists_of_functions_are_gone_through_while_porting() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const steps = [(text) => text.trim(), (text) => `${text} ${data.unit}`]
                let label = data.label
                for (const step of steps) label = step(label)
                data.label = label
                data.cells = [{ key: 'a' }, { key: 'b', format: (value) => value * 2 }]
                    .map(({ key, format }) => (format ? format(data[key]) : data[key]))
                return data
            }"
        ),
        "let mut label: Option<Value> = args.data.prop(\"label\").cloned();\n\
         label = label.trimmed().to_json();\n\
         label = Some(Value::from(format!(\"{} {}\", label.to_text(), args.data.prop(\"unit\").to_text())));\n\
         args.data.assign(\"label\", &label);\n\
         let value = json!([args.data.prop(\"a\").cloned(), (args.data.prop(\"b\").to_number() * 2.0)]);\n\
         args.data.assign(\"cells\", value);\n\
         Some(args.data)"
    );
}

#[test]
fn jobs_are_run_by_the_app() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = async ({ data, req }) => {
                const job = await req.payload.jobs.queue({ input: {}, req, task: 'remind' })
                const { jobStatus } = await req.payload.jobs.runByID({ id: job.id })
                data.jobs = jobStatus
                await req.payload.jobs.run({ allQueues: true, sequential: true, silent: true })
                await req.payload.jobs.cancel({ queue: 'daily', where: { taskSlug: { equals: 'remind' } } })
                return data
            }"
        ),
        "let job = args.req.cms.queue(QueueJob::new().input(Document::new()).req(&args.req).task(\"remind\")).await?;\n\
         let source = json!(args.req.cms.run(RunJobs::new().id(job.prop(\"id\").to_id())).await?);\n\
         args.data.assign(\"jobs\", source.prop(\"jobStatus\"));\n\
         args.req.cms.run(RunJobs::new().all_queues(true).sequential(true).silent(json!(true))).await?;\n\
         args.req.cms.cancel(CancelJobs::new().queue(\"daily\").filter(field(\"taskSlug\").equals(\"remind\"))).await?;\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn errors_are_told_apart_in_a_helper() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { APIError } from 'payload'
            class TooMany extends Error {
                constructor(count) {
                    super(`Only ${count} are allowed`)
                    this.name = 'TooMany'
                }
            }
            const answer = (error) => {
                if (error instanceof APIError) return Response.json({ a: error.message }, { status: error.status })
                if (error instanceof Error) return Response.json({ b: error.message }, { status: 409 })
                return Response.json({}, { status: 500 })
            }
            const rule = async (req) => {
                try {
                    const { limit } = await req.json()
                    if (limit > 9) throw new TooMany(9)
                    const found = await req.payload.find({ collection: 'posts', limit })
                    return Response.json(found.docs)
                } catch (error) {
                    return answer(error)
                }
            }"
        ),
        "match run_async(async {\n\
         let source = read_json(&req).await?;\n\
         if source.prop(\"limit\").to_number() > 9.0 {\n\
         return Err(Error::internal(\"Only 9 are allowed\").with_name(\"TooMany\"));\n}\n\
         let found = req.cms.find(Find::new(\"posts\")\
         .when_some(count_of(source.prop(\"limit\")), |query, own| query.limit(own))).await?;\n\
         json_response(StatusCode::OK, &found.docs.iter().cloned().collect::<Value>())\n}).await {\n\
         Ok(value) => Ok(value),\n\
         Err(error) => {\n\
         if error.is_api_error(&[\"TooMany\"]) {\n\
         return json_response(status_code(error.status.as_u16())?, \
         &Document::new().with(\"a\", &error.message));\n}\n\
         json_response(StatusCode::CONFLICT, &Document::new().with(\"b\", &error.message))\n}\n}"
    );
}

#[test]
fn helpers_can_give_a_response() {
    let app = "const guard = (req) => {
            const key = req.headers.get('x-key')
            if (key) return null
            return Response.json({ error: 'No key' }, { status: 401 })
        }
        const parsed = (req) => {
            const id = req.query.id
            if (!id) return { ok: false, response: new Response('No id', { status: 400 }) }
            return { ok: true, id }
        }
        const loaded = async (req) => {
            const { docs } = await req.payload.find({ collection: 'posts', req })
            if (!docs.length) return new Response(null, { status: 404 })
            return docs[0]
        }
        const rule = async (req) => {";
    let start = "fn guard(req: &Req) -> Result<Option<Response>> {";
    let given = body(
        &ENDPOINT,
        &format!(
            "{app} const refused = guard(req)\n if (refused) return refused\n return Response.json(1) }}"
        ),
    );
    assert!(given.starts_with(start), "{given}");
    assert!(
        given.contains(
            "let refused = guard(&req)?;\n\
             if let Some(refused) = refused {\nreturn Ok(refused);\n}\n"
        ),
        "{given}"
    );
    let given = body(
        &ENDPOINT,
        &format!(
            "{app} const input = parsed(req)\n if (!input.ok) return input.response\n return Response.json(input.id) }}"
        ),
    );
    assert!(
        given.contains("fn parsed(req: &Req) -> Result<Answer> {"),
        "{given}"
    );
    assert!(
        given.contains(
            "if !input.value.prop(\"ok\").is_truthy() {\nreturn input.response.answered();\n}\n\
             json_response(StatusCode::OK, &input.value.prop(\"id\"))"
        ),
        "{given}"
    );
    let given = body(
        &ENDPOINT,
        &format!(
            "{app} const post = await loaded(req)\n if (post instanceof Response) return post\n return Response.json(post.title) }}"
        ),
    );
    assert!(
        given.contains(
            "if post.response.is_some() {\nreturn post.response.answered();\n}\n\
             json_response(StatusCode::OK, &post.value.prop(\"title\"))"
        ),
        "{given}"
    );
}

#[test]
fn every_blocker_of_a_function_is_named() {
    let given = reasons(
        &ENDPOINT,
        "import { track, connect } from 'somewhere'
        const total = (list) => {
            debugger
            return list.reduce((sum, item) => sum + track(item), 0)
        }
        const rule = async (req) => {
            const connection = await connect(req.query.id)
            const rows = await connection.load('posts')
            const names = req.query.names.map((name) => name.trim())
            if (names.length === 0) {
                eval(names[0])
                return Response.json({ sum: total(rows) })
            }
            for (const row of rows) row.send()
            return Response.json({ names, at: performance.mark('x') })
        }",
    );
    assert_eq!(
        given,
        [
            "calls `eval`",
            "calls `total`, which uses `debugger`",
            "waits for `connect(req.query.id)`",
            "calls `total`, which calls `track`",
            "calls `performance.mark`",
        ]
    );
}

fn levels(level: impl Fn(usize, usize) -> String) -> String {
    (1..=25).map(|at| level(at, at - 1) + "\n").collect()
}

#[test]
fn helpers_that_call_each_other_take_few_steps() {
    let steps = levels(|at, next| {
        format!(
            "const step{at} = (x) => {{ const y = step{next}(x.next); return {{ y, at: {at} }} }}"
        )
    });
    let checks = levels(|at, next| {
        format!(
            "const check{at} = (x) => {{
                if (!x) throw new Error('level {at}')
                const own = check{next}(x.next)
                if (!own.at) return check{next}(x.other)
                return {{ own, at: {at} }}
            }}"
        )
    });
    let wraps = levels(|at, next| {
        format!(
            "const wrap{at} = (x) => {{ const y = wrap{next}(x); return [y, wrap{next}(x.b)] }}"
        )
    });
    let wraps = format!(
        "const fill = (x) => x.items.map((item) => fillOne(item))
        const fillOne = (x) => {{ if (x.items) return fill(x); return wrap25(x) }}
        const wrap0 = (x) => {{ if (x.a) return fill(x.a); return track(x) }}
        {wraps}"
    );
    let nested = |level: fn(usize, String) -> String| {
        (1..=25).fold("track(data)".to_string(), |all, at| level(at, all))
    };
    let texts = nested(|at, all| format!("String({all}).replace('{at}', '').trim()"));
    let functions = nested(|at, all| {
        format!("apply(data, (x{at}) => {{ const y{at} = {all}; return y{at} }})")
    });
    for (helpers, value) in [
        (
            format!("const step0 = (x) => track(x)\n{steps}"),
            "step25(data)",
        ),
        (
            format!("const check0 = (x) => track(x)\n{checks}"),
            "check25(data)",
        ),
        (wraps, "fill(data)"),
        (String::new(), &texts),
        (
            "const apply = (x, own) => { const y = own(x); return { y } }".into(),
            &functions,
        ),
    ] {
        let source = format!(
            "{helpers}
            const rule = async (req) => {{
                const data = await req.json()
                return Response.json({{ value: {value} }})
            }}"
        );
        let thread = std::thread::Builder::new().stack_size(64 << 20);
        let work = thread.spawn(move || reasons(&ENDPOINT, &source)).unwrap();
        let given = work.join().unwrap();
        assert_eq!(given.len(), 1, "{given:?}");
        assert!(given[0].ends_with("calls `track`"), "{given:?}");
    }
}

#[test]
fn functions_that_take_too_many_steps_stay_by_hand() {
    let values: String = (0..90)
        .map(|at| {
            format!("a{at}: [track{at}(req.query.a), req.query.b + req.query.c + req.query.d], ")
        })
        .collect();
    let given = reasons(
        &ENDPOINT,
        &format!("const rule = async (req) => Response.json({{ {values} }})"),
    );
    assert_eq!(given[..2], ["calls `track0`", "calls `track1`"]);
    assert!(given.len() < 90);
    let last = "takes too many steps to convert, so reasons can be missing";
    assert_eq!(given.last().unwrap(), last);
}

#[test]
fn hooks_before_an_operation_change_its_arguments() {
    let body =
        |code: &str| port(&BEFORE_OPERATION, &format!("const rule = {code}")).map(|(_, body)| body);
    assert_eq!(
        body(
            "({ args, operation }) => {
                if (operation === 'read') {
                    args.where = { and: [args.where ?? {}, { hidden: { equals: false } }] }
                }
                if (args.draft !== true) args.draft = true
                args.limit ??= 10
                delete args.where.old
                return args
            }"
        )
        .unwrap(),
        "if args.operation == HookOperation::Read {\n\
         let value = Some(Value::from(Document::new().with(\"and\", json!([\
         args.args.arg(\"where\").defined_or(json!({})), \
         { \"hidden\": { \"equals\": false } }]))));\n\
         args.args.set_arg(\"where\", value)?;\n}\n\
         if !args.args.arg(\"draft\").is(true) {\n\
         args.args.set_arg(\"draft\", true)?;\n}\n\
         let value = args.args.arg(\"limit\").defined_or(10);\n\
         args.args.set_arg(\"limit\", value)?;\n\
         args.args.set_arg_at(&[\"where\", \"old\"], None::<Value>)?;\n\
         Ok(Some(args.args))"
    );
    assert_eq!(
        body("({ args }) => ({ ...args, where: { ...args.where, a: { equals: 1 } }, depth: 0 })")
            .unwrap(),
        "let value = Some(Value::from(Document::new().with_all(args.args.arg(\"where\"))\
         .with(\"a\", json!({ \"equals\": 1 }))));\n\
         Ok(Some(args.args.with_arg(\"where\", value)?.with_arg(\"depth\", 0)?))"
    );
    assert_eq!(
        body(
            "({ args, req }) => {
                const old = args.where
                args.where = {}
                req.context.old = old
            }"
        )
        .unwrap(),
        "let old = args.args.arg(\"where\");\n\
         args.args.set_arg(\"where\", json!({}))?;\n\
         args.req.context.assign(\"old\", &old);\n\
         Ok(Some(args.args))"
    );
    assert_eq!(
        body("({ args }) => { args.collection = 'other'; return args }").unwrap_err(),
        ["sets \"collection\" of the arguments of an operation"]
    );
}

#[test]
fn values_kept_before_a_change_inside_of_them_stay_by_hand() {
    let reasons = |code: &str| port(&BEFORE_OPERATION, code).unwrap_err();
    for code in [
        "const rule = ({ args, req }) => {
            const old = args.where
            args.where.title = {}
            req.context.old = old
        }",
        "const rule = ({ req }) => {
            const old = req.context.list
            req.context.list.push(1)
            req.context.old = old
        }",
    ] {
        assert_eq!(reasons(code)[0], "reads `old` after it changed");
    }
}

#[test]
fn the_context_of_a_request_is_read_by_computed_names() {
    assert_eq!(
        port(
            &BEFORE_OPERATION,
            "const rule = ({ args, req }) => {
                const key = `seen:${args.id}`
                if (req.context[key]) delete req.context[key]
                else req.context[key] = { at: req.context[args.id]?.at }
                req.context.seen[key] = true
            }"
        )
        .unwrap()
        .1,
        "let key = format!(\"seen:{}\", args.args.id_ref().to_text());\n\
         if args.req.context.get(&key).is_truthy() {\nargs.req.context.remove(&key);\n} else {\n\
         args.req.context.assign(&key, Document::new().with(\"at\", \
         args.req.context.get(&args.args.id_ref().to_text()).prop(\"at\")));\n}\n\
         args.req.context.assign_at(&[\"seen\", &key], true);\nNone"
    );
}
#[test]
fn calls_stay_when_nothing_uses_their_result() {
    let answer = |line: &str| {
        port(
            &ENDPOINT,
            &format!(
                "import {{ track }} from 'somewhere'
                const save = async (req) => {{
                    await req.payload.create({{ collection: 'posts', data: {{}}, req }})
                }}
                const make = async (req) => {{
                    const made = await req.payload.create({{ collection: 'posts', data: {{}}, req }})
                    return made.title
                }}
                const greet = (_name) => {{ console.log('hello') }}
                const card = ({{ a, b }}) => {{
                    if (!a) return b
                    return {{ a, b }}
                }}
                const rule = async (req) => {{
                    {line}
                    return Response.json({{ ok: true }})
                }}"
            ),
        )
    };
    for line in [
        "const saved = await save(req)",
        "const made = await make(req)",
        "const { made } = await make(req)",
        "const [one] = await Promise.all([1, make(req)])",
        "const [one, two] = await Promise.all([1, save(req)])",
        "const both = { a: await save(req) }",
        "const saved = (await save(req)) ?? 1",
        "const made = await make(req), other = made.title",
        "greet(await make(req))",
        "return Response.json(card(await make(req)))",
        "return Response.json({ saved: await save(req) })",
    ] {
        let (_, body) = answer(line).unwrap();
        let (_, last) = body.rsplit_once("\n}\n").unwrap();
        let calls = last.matches("make(&req)").count() + last.matches("save(&req)").count();
        assert_eq!(calls, 1, "{line}\n{last}");
    }
    for line in [
        "const a = track(req)",
        "const a = await track(req)",
        "const a = await track(req), b = a.b, c = { b }",
        "const [a, b] = [1, track(req)]",
        "const [a] = await Promise.all([1, track(req)])",
        "const a = req.query.a.map((x) => track(x))",
        "const a = new Track(req)",
        "greet(track(req))",
        "return Response.json(card({ a: 1, b: 2, c: track(req) }))",
        "try { const a = await track(req) } catch {}",
    ] {
        assert!(answer(line).is_err(), "{line}");
    }
}

#[test]
fn a_helper_opens_a_transaction_around_a_given_function() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { sql } from '@payloadcms/db-postgres'
            const locked = async (payload, ids, work, req) => {
                const id = req.transactionID ?? (await payload.db.beginTransaction())
                const isOwn = id !== req.transactionID
                const db = payload.db.sessions[String(id)].db
                try {
                    for (const one of ids) {
                        await db.execute(sql`select pg_advisory_xact_lock(${BigInt(one)})`)
                    }
                    const result = await work({ ...req, transactionID: id })
                    if (isOwn) await payload.db.commitTransaction(id)
                    return result
                } catch (error) {
                    if (isOwn) await payload.db.rollbackTransaction(id)
                    throw error
                }
            }
            const rule = async (req) => {
                const post = await locked(req.payload, [2, 1], (own) => {
                    return req.payload.create({ collection: 'posts', data: {}, req: own })
                }, req)
                return Response.json(post)
            }"
        ),
        "async fn locked<'f>(cms: &Cms, ids: Option<&Value>, work: impl Fn(Req) -> \
         BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f, req: &Req) -> \
         Result<Option<Value>> {\n\
         let id = match req.transaction.clone() {\n\
         Some(own) => Some(own),\n\
         None => cms.db.begin_transaction().await?,\n\
         };\n\
         let is_own = id.as_ref() != req.transaction.as_ref();\n\
         let db = cms.drizzle_session(id.as_ref());\n\
         match run_async(async {\n\
         for one in ids.each().iter() {\n\
         db.clone().connected()?.execute(sql(\"select pg_advisory_xact_lock($1)\", \
         [Some(Value::from(big_int(one)?.to_string()))])).await?;\n\
         }\n\
         let result = work(request_with(req, id.as_ref())).await?;\n\
         if is_own {\n\
         commit_if_open(cms, id.as_ref()).await?;\n\
         }\n\
         Ok(result)\n\
         }).await {\n\
         Ok(value) => Ok(value),\n\
         Err(error) => {\n\
         if is_own {\n\
         roll_back_if_open(cms, id.as_ref()).await?;\n\
         }\n\
         Err(error)\n\
         }\n\
         }\n\
         }\n\
         let post = locked(&req.cms, Some(&json!([2, 1])), |own| {\n\
         let req = &req;\n\
         Box::pin(async move {\n\
         Ok(Some(Value::from(req.cms.create(Create::new(\"posts\", \
         Document::new()).req(&own)).await?)))\n\
         })\n\
         }, &req).await?;\n\
         json_response(StatusCode::OK, &post)"
    );
}

#[test]
fn requests_are_made_from_a_transaction_or_a_user() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { createPayloadRequest } from 'payload'
            const rule = async (req) => {
                const { payload } = req
                const transactionID = await payload.db.beginTransaction()
                const own = await createPayloadRequest({ payload, req: { transactionID } })
                await payload.create({ collection: 'posts', data: {}, req: { transactionID } })
                await payload.create({ collection: 'posts', data: {}, req: { user: req.user, context: { a: 1 } } })
                await payload.create({ collection: 'posts', data: {}, req: own })
                await payload.db.commitTransaction(transactionID)
                return Response.json({})
            }"
        ),
        "let transaction_id = req.cms.db.begin_transaction().await?;\n\
         let own = req.cms.request(RequestOptions { req: Some(request_in(&req.cms, \
         transaction_id.as_ref())), ..RequestOptions::default() });\n\
         req.cms.create(Create::new(\"posts\", Document::new()).req(&request_in(&req.cms, \
         transaction_id.as_ref()))).await?;\n\
         req.cms.create(Create::new(\"posts\", \
         Document::new()).user(req.user.clone()).context(document! { \"a\": 1 })).await?;\n\
         req.cms.create(Create::new(\"posts\", Document::new()).req(&own)).await?;\n\
         commit_if_open(&req.cms, transaction_id.as_ref()).await?;\n\
         json_response(StatusCode::OK, &json!({}))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "import { createPayloadRequest } from 'payload'
            const rule = async ({ payload }) => {
                const own = await createPayloadRequest({ payload })
                const id = await payload.db.beginTransaction()
                if (id) own.transactionID = id
                await payload.create({ collection: 'posts', data: {}, req: own })
                if (id) await payload.db.commitTransaction(id)
                return Response.json({})
            }"
        ),
        "let mut own = req.cms.request(RequestOptions::default());\n\
         let id = req.cms.db.begin_transaction().await?;\n\
         if id.is_some() {\n\
         own = own.with(|parts| parts.transaction = id.clone());\n\
         }\n\
         req.cms.create(Create::new(\"posts\", Document::new()).req(&own)).await?;\n\
         if id.is_some() {\n\
         commit_if_open(&req.cms, id.as_ref()).await?;\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn big_integers_are_computed_and_written_as_text() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { count, price } = req.query
                const total = BigInt(count) * 3n + 1n
                let left = total
                while (left > 10n) left -= 4n
                if (total === 0n) return Response.json({ none: true })
                const key = BigInt.asIntN(64, (7n << 32n) ^ total)
                return Response.json({
                    hex: key.toString(16),
                    isSmall: 2n ** 40n > total,
                    left: Number(left),
                    total: `${total}`,
                })
            }"
        ),
        "let total = big_add(big_multiply(big_int(req.query.prop(\"count\"))?, 3)?, 1)?;\n\
         let mut left: i128 = total;\n\
         while left > 10 {\n\
         left = big_subtract(left, 4)?;\n\
         }\n\
         if total == 0 {\n\
         return json_response(StatusCode::OK, &json!({ \"none\": true }));\n\
         }\n\
         let key = as_int_n(64, big_shift_left(7, 32)? ^ total);\n\
         json_response(StatusCode::OK, &Document::new().with(\"hex\", big_text(key, \
         16)).with(\"isSmall\", 1099511627776 > total).with(\"left\", left as \
         f64).with(\"total\", total.to_string()))"
    );
}

#[test]
fn jobs_are_queued_in_the_background_and_for_later() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const later = new Date(Date.now() + 60_000)
                void req.payload.jobs
                    .queue({ task: 'remind', input: {}, waitUntil: later })
                    .then((job) => req.payload.logger.info(`Job ${job.id}`))
                    .catch((err) => req.payload.logger.error({ err, path: 'x' }, 'Not queued'))
                const { at } = req.query
                await req.payload.jobs.queue({
                    task: 'remind',
                    input: {},
                    waitUntil: at ? new Date(at) : undefined,
                })
                await req.payload.jobs.cancelByID({ id: 1 })
                return Response.json({})
            }"
        ),
        "let later = time_of(now_ms() + 60000.0);\n\
         {\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         if let Err(err) = run_async(async {\n\
         let job = \
         req.cms.queue(QueueJob::new().task(\"remind\").input(Document::new()).wait_until(valid_iso_date(later)?)).await?;\n\
         log::info(format!(\"Job {}\", job.prop(\"id\").to_text()));\n\
         Ok(())\n\
         }).await {\n\
         log::error(format!(\"{} Not queued\", log::text(Document::new().with(\"err\", \
         err.error_text()).with(\"path\", \"x\"))));\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         req.cms.queue(QueueJob::new().task(\"remind\").input(Document::new()).when_some(if \
         req.query.prop(\"at\").is_truthy() { \
         Some(valid_iso_date(time_of(req.query.prop(\"at\")))?) } else { None }, |query, own| \
         query.wait_until(own))).await?;\n\
         req.cms.cancel(CancelJobs::new().id(1_i64)).await?;\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn errors_are_made_kept_and_written_to_the_log() {
    assert_eq!(
        body(
            &ENDPOINT,
            "class LimitError extends Error {
                constructor(message, options) {
                    super(message, options)
                    this.name = 'LimitError'
                }
            }
            const missing = (what) => {
                const error = new Error(`${what} is missing`)
                error.status = 404
                error.code = 'MISSING'
                return error
            }
            const rule = async (req) => {
                if (!req.query.id) throw missing('The id')
                if (!req.query.at) throw Object.assign(new Error('Later'), { status: 503 })
                let failed = null
                try {
                    await req.payload.delete({ collection: 'posts', id: 1, req })
                } catch (err) {
                    failed = err
                    console.error('Failed', { err, id: 1 }, err.stack)
                }
                if (failed) throw new LimitError('No room', { cause: failed })
                return Response.json({})
            }"
        ),
        "fn missing(what: Option<&Value>) -> Error {\n\
         let mut error = Error::internal(format!(\"{} is missing\", \
         what.to_text())).with_name(\"Error\");\n\
         error.set_part(\"status\", 404);\n\
         error.set_part(\"code\", \"MISSING\");\n\
         error\n\
         }\n\
         if !req.query.prop(\"id\").is_truthy() {\n\
         return Err(missing(Some(&Value::from(\"The id\"))));\n\
         }\n\
         if !req.query.prop(\"at\").is_truthy() {\n\
         return Err(Error::api(\"Later\", \
         StatusCode::SERVICE_UNAVAILABLE).with_name(\"Error\"));\n\
         }\n\
         let mut failed: Option<Error> = None;\n\
         if let Err(err) = run_async(async {\n\
         req.cms.delete_by_id(DeleteById::new(\"posts\", 1_i64).req(&req)).await?;\n\
         Ok(())\n\
         }).await {\n\
         failed = Some(err);\n\
         log::error(format!(\"Failed {} {}\", log::text(Document::new().with(\"err\", \
         failed.error_text()).with(\"id\", 1)), failed.error_text()));\n\
         }\n\
         if failed.is_some() {\n\
         return Err(Error::internal(\"No room\").with_name(\"LimitError\").with_parts(json!({ \
         \"cause\": failed.error_cause() })));\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "import { APIError } from 'payload'
            function asApiError(err) {
                if (err instanceof APIError) return err
                return new APIError('Not saved', 409)
            }
            const rule = async (req) => {
                const [first] = await Promise.allSettled([req.payload.count({ collection: 'posts' })])
                if (first.status === 'rejected') throw first.reason
                try {
                    await req.payload.delete({ collection: 'posts', id: 1, req })
                } catch (err) {
                    if (req.query.raw) return Response.json({ error: err }, { status: 500 })
                    err.message = 'Not deleted'
                    throw asApiError(err)
                }
                return Response.json({})
            }"
        ),
        "let source = json!([settled(run_async(async {\n\
         Ok(Some(json!(req.cms.count(Count::new(\"posts\")).await?)))\n\
         }).await)]);\n\
         if source.prop(0).prop(\"status\").is(\"rejected\") {\n\
         return Err(error_from(source.prop(0).prop(\"reason\")));\n\
         }\n\
         if let Err(mut err) = run_async(async {\n\
         req.cms.delete_by_id(DeleteById::new(\"posts\", 1_i64).req(&req)).await?;\n\
         Ok(())\n\
         }).await {\n\
         if req.query.prop(\"raw\").is_truthy() {\n\
         return json_response(StatusCode::INTERNAL_SERVER_ERROR, \
         &Document::new().with(\"error\", err.error_json()));\n\
         }\n\
         err.set_part(\"message\", \"Not deleted\");\n\
         return Err(run(|| {\n\
         if err.is_api_error(&[]) {\n\
         return err;\n\
         }\n\
         Error::api(\"Not saved\", StatusCode::CONFLICT)\n\
         }));\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn the_user_of_a_request_can_be_set() {
    assert_eq!(
        body(
            &AUTHORIZE,
            "const rule = async ({ overrideAccess, pluginConfig, req }) => {
                const user = await req.payload.findByID({ collection: 'users', id: 1 })
                req.user = user ?? null
                return {
                    items: pluginConfig.items.filter((item) => ['find', 'count'].includes(item.mcpName)),
                    overrideAccess,
                }
            }"
        ),
        "let user = args.req.cms.find_by_id(FindById::new(\"users\", 1_i64)).await?;\n\
         args.req = args.req.with(|parts| parts.user = \
         user.defined_or(Value::Null).object().map(User::from));\n\
         Ok(AuthorizedMcp { items: args.items.iter().filter(|item| [\"find\", \
         \"count\"].iter().any(|item_2| \
         item.mcp_name.is(item_2))).cloned().collect::<Vec<_>>(), override_access: \
         args.override_access, user: args.req.user.clone() })"
    );
    assert_eq!(
        body(
            &AUTHORIZE,
            "const rule = ({ pluginConfig, req }) => {
                req.user = null
                return { items: req.headers.has('x-own') ? pluginConfig.items : [], overrideAccess: false }
            }"
        ),
        "args.req = args.req.with(|parts| parts.user = None);\n\
         AuthorizedMcp { items: if args.req.headers.contains_key(\"x-own\") { \
         args.items.clone() } else { Vec::new() }, override_access: false, user: \
         args.req.user.clone() }"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const load = async (req) => {
                const { docs } = await req.payload.find({ collection: 'users', limit: 1, req })
                return docs[0] ?? null
            }
            const rule = async (req) => {
                req.user = await load(req)
                return Response.json({ user: req.user })
            }"
        ),
        "async fn load(req: &Req) -> Result<Option<Value>> {\n\
         let source = req.cms.find(Find::new(\"users\").limit(1).req(req)).await?;\n\
         Ok(source.docs.first().defined_or(Value::Null))\n\
         }\n\
         let user = load(&req).await?.object().map(User::from);\n\
         req = req.with(|parts| parts.user = user);\n\
         json_response(StatusCode::OK, &Document::new().with(\"user\", &req.user))"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data, req }) => {
                req.user = null
                return data
            }"
        ),
        "changes the user of a request for others"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { docs } = await req.payload.find({ collection: 'users', req })
                return Response.json(docs.filter((item) => ['a', 'b'].includes(item.title)))
            }"
        ),
        "let source = req.cms.find(Find::new(\"users\").req(&req)).await?;\n\
         json_response(StatusCode::OK, &source.docs.iter().filter(|item| [\"a\", \
         \"b\"].iter().any(|item_2| \
         item.prop(\"title\").is(item_2))).cloned().collect::<Vec<_>>().into_iter().collect::<Value>())"
    );
}

#[test]
fn hashes_grow_in_steps() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "import { createHash, createHmac } from 'crypto'
            const rule = ({ value }) => {
                const hash = createHash('sha256').update('a').update(value.name)
                for (const part of value.parts) hash.update(part)
                return hash.digest('hex')
            }"
        ),
        "let mut hash = Hash::sha256().update(\"a\").update(args.value.prop(\"name\"));\n\
         for part in args.value.prop(\"parts\").each().iter() {\n\
         hash.add(part);\n\
         }\n\
         Some(Value::from(text_of(&hash.digest(), \"hex\")))"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "import crypto from 'crypto'
            const rule = ({ value }) => crypto.createHmac('sha256', 'key').update(value).update('b').digest('base64')"
        ),
        "Some(Value::from(text_of(&Hash::hmac_sha256(\"key\").update(&args.value).update(\"b\").digest(), \
         \"base64\")))"
    );
}

#[test]
fn texts_are_searched_and_replaced_by_functions() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => {
                const at = value.search(/[?#]/)
                return at === -1 ? value : value.slice(0, at)
            }"
        ),
        "let at = args.value.found_at(pattern!(\"[?#]\"));\n\
         if at.is(-1) { args.value } else { args.value.slice(0, at) }"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value, data }) =>
                value.replace(/\\{(\\w+)\\}/g, (whole, name) => {
                    const own = data[name]
                    if (own === undefined) return whole
                    return String(own).toUpperCase()
                })"
        ),
        "args.value.replaced_with(pattern!(r\"\\{(\\w+)\\}\", \"g\"), |found| {\n\
         let own = args.data.prop(&found.group(1).to_text()).cloned();\n\
         if own.is_undefined() {\n\
         return found.group(0).to_json();\n\
         }\n\
         own.to_text().upper_case().to_json()\n\
         }).to_json()"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const quoted = (text) => `<${text}>`
            const rule = ({ value }) => value.replaceAll('a', quoted).replace(/b+/, encodeURIComponent)"
        ),
        "args.value.replaced_all_with(\"a\", |found| format!(\"<{}>\", \
         found.group(0).to_text())).replaced_with(pattern!(\"b+\"), |found| \
         encode_uri_component(found.group(0)).to_string()).to_json()"
    );
    assert_eq!(
        reason(
            &FIELD_HOOK,
            "const rule = ({ value }) => value.replace(/a/g, (whole, at) => whole + at)"
        ),
        "asks where a text was found"
    );
}

#[test]
fn options_are_put_together_from_parts() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { title } = req.query
                const base = { collection: 'posts', depth: 0, req }
                const all = await req.payload.find({ ...base, limit: 5 })
                const own = await req.payload.find({
                    ...base,
                    ...(title ? { where: { title: { equals: title } } } : { limit: 1 }),
                    ...(req.user && { user: req.user }),
                })
                return Response.json({ all: all.totalDocs, own: own.docs })
            }"
        ),
        "let all = req.cms.find(Find::new(\"posts\").depth(0).req(&req).limit(5)).await?;\n\
         let own = \
         req.cms.find(Find::new(\"posts\").depth(0).req(&req).when(req.query.prop(\"title\").is_truthy(), \
         |query| \
         query.filter(field(\"title\").equals(req.query.prop(\"title\").cloned()))).when(!req.query.prop(\"title\").is_truthy(), \
         |query| query.limit(1)).when(req.user.is_some(), |query| \
         query.user(req.user.clone()))).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"all\", \
         all.info.total_docs).with(\"own\", own.docs.iter().cloned().collect::<Value>()))"
    );
}

#[test]
fn files_are_read_written_and_found() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import fs from 'fs'
            import { readFile } from 'fs/promises'
            import path from 'path'
            const rule = async (req) => {
                const folder = path.resolve(process.cwd(), 'data')
                const file = path.join(folder, String(req.query.name))
                if (!path.isAbsolute(file) || !fs.existsSync(file)) return Response.json({}, { status: 404 })
                const text = await readFile(file, 'utf8')
                const { size } = await fs.promises.stat(file)
                fs.mkdirSync(folder, { recursive: true })
                await fs.promises.writeFile(path.join(folder, 'last.txt'), text)
                return Response.json({ text, size, names: fs.readdirSync(folder), at: path.relative(folder, file) })
            }"
        ),
        "let folder = app_path(\"data\");\n\
         let file = join_paths([folder.string(), \
         req.query.prop(\"name\").to_text().string()])?;\n\
         if !is_absolute(&file)? || !fs::exists_sync(&file) {\n\
         return json_response(StatusCode::NOT_FOUND, &json!({}));\n\
         }\n\
         let text = text_of(&fs::read_file(&file).await?, \"utf8\");\n\
         let source = fs::stat(&file).await?;\n\
         fs::mkdir_sync(&folder, true)?;\n\
         fs::write_file(app_path(\"data/last.txt\"), &text).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"text\", &text).with(\"size\", \
         source.size).with(\"names\", fs::readdir_sync(&folder)?).with(\"at\", \
         relative_path(&folder, &file)?))"
    );
    assert_eq!(
        reason(
            &ENDPOINT,
            "import fs from 'fs'
            const rule = async () => {
                fs.readFile('a.txt', (error, text) => {})
                return Response.json({})
            }"
        ),
        "calls `fs.readFile` of a package"
    );
}

#[test]
fn classes_of_values_are_known() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => {
                if (value && value.constructor === Object) return 'plain'
                return Object.getPrototypeOf(value) === Object.prototype
            }"
        ),
        "if args.value.is_truthy() && args.value.constructor_name().is(\"Object\") {\n\
         return Some(Value::from(\"plain\"));\n\
         }\n\
         Some(Value::from(args.value.constructor_name().is(\"Object\")))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                try {
                    return Response.json(await req.payload.count({ collection: 'posts' }))
                } catch (error) {
                    return Response.json({ name: error.constructor.name }, { status: 500 })
                }
            }"
        ),
        "match run_async(async {\n\
         json_response(StatusCode::OK, &req.cms.count(Count::new(\"posts\")).await?)\n\
         }).await {\n\
         Ok(value) => Ok(value),\n\
         Err(error) => {\n\
         json_response(StatusCode::INTERNAL_SERVER_ERROR, &Document::new().with(\"name\", \
         error.class_name()))\n\
         }\n\
         }"
    );
}

#[test]
fn list_callbacks_can_throw() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "import { APIError } from 'payload'
            const rule = ({ data }) => {
                data.kept = data.tags.filter((tag) => {
                    if (tag === 'x') throw new APIError('No x', 400)
                    return tag !== 'y'
                })
                const found = data.items.find((item) => {
                    if (!item.id) throw new Error('No id')
                    return item.id === 1
                })
                if (data.items.every((item) => { if (!item.name) throw new Error('No name'); return true })) data.found = found.name
                return data
            }"
        ),
        "let value = args.data.prop(\"tags\").try_filter(|tag, _| {\n\
         if tag.is(\"x\") {\n\
         return Err(Error::api(\"No x\", StatusCode::BAD_REQUEST));\n\
         }\n\
         Ok(!tag.is(\"y\"))\n\
         })?;\n\
         args.data.assign(\"kept\", value);\n\
         let found = args.data.prop(\"items\").try_find(|item, _| {\n\
         if !item.prop(\"id\").is_truthy() {\n\
         return Err(Error::internal(\"No id\").with_name(\"Error\"));\n\
         }\n\
         Ok(item.prop(\"id\").is(1))\n\
         })?;\n\
         if args.data.prop(\"items\").try_all(|item, _| {\n\
         if !item.prop(\"name\").is_truthy() {\n\
         return Err(Error::internal(\"No name\").with_name(\"Error\"));\n\
         }\n\
         Ok(true)\n\
         })? {\n\
         args.data.assign(\"found\", found.prop(\"name\"));\n\
         }\n\
         Ok(Some(args.data))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                data.sum = data.items.reduce((sum, item) => {
                    if (item.price < 0) throw new Error('Too cheap')
                    return sum + item.price
                }, 0)
                return data
            }"
        ),
        "let value = {\n\
         let mut sum: Option<Value> = Some(json!(0));\n\
         for item in args.data.prop(\"items\").list().into_iter().flatten() {\n\
         sum = run(|| -> Result<Option<Value>> {\n\
         if item.prop(\"price\").to_number() < 0.0 {\n\
         return Err(Error::internal(\"Too cheap\").with_name(\"Error\"));\n\
         }\n\
         Ok(Some(add(&sum, item.prop(\"price\"))))\n\
         })?;\n\
         }\n\
         sum\n\
         };\n\
         args.data.assign(\"sum\", value);\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn a_list_can_grow_while_it_is_gone_through() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const queue = [data.first]
                for (const item of queue) {
                    if (item.next) queue.push(item.next)
                }
                data.all = queue
                return data
            }"
        ),
        "let mut queue: Option<Value> = Some(json!([args.data.prop(\"first\").cloned()]));\n\
         let mut at = 0;\n\
         while queue.prop(at).is_some() {\n\
         let item = queue.prop(at).cloned();\n\
         at += 1;\n\
         if item.prop(\"next\").is_truthy() {\n\
         queue.append(item.prop(\"next\"));\n\
         }\n\
         }\n\
         args.data.assign(\"all\", &queue);\n\
         Some(args.data)"
    );
}

#[test]
fn given_functions_change_what_is_around_them() {
    assert_eq!(
        body(
            &ENDPOINT,
            "async function inOrder(items, work) {
                for (const item of items) await work(item)
            }
            const rule = async (req) => {
                let total = 0
                const names = []
                await inOrder([1, 2], async (id) => {
                    const { totalDocs } = await req.payload.count({ collection: 'posts', where: { id: { equals: id } } })
                    total += totalDocs
                    names.push(`n${id}`)
                })
                return Response.json({ total, names })
            }"
        ),
        "async fn in_order<'f>(items: Option<&Value>, work: impl Fn(Option<Value>) -> \
         BoxFuture<'f, Result<Option<Value>>> + Send + Sync + 'f) -> Result<()> {\n\
         for item in items.each().iter() {\n\
         work(item.to_json()).await?;\n\
         }\n\
         Ok(())\n\
         }\n\
         let total_lock: Common<Option<Value>> = Common::new(Some(json!(0)));\n\
         let names_lock: Common<Option<Value>> = Common::new(Some(json!([])));\n\
         in_order(Some(&json!([1, 2])), |id| {\n\
         let total_lock = &total_lock;\n\
         let names_lock = &names_lock;\n\
         let req = &req;\n\
         Box::pin(async move {\n\
         let source = \
         req.cms.count(Count::new(\"posts\").filter(field(\"id\").equals(id.clone()))).await?;\n\
         let mut total = total_lock.lock();\n\
         let mut names = names_lock.lock();\n\
         *total = Some(add(&*total, source.total_docs));\n\
         names.append(format!(\"n{}\", id.to_text()));\n\
         Ok(None)\n\
         })\n\
         }).await?;\n\
         let total = total_lock.lock();\n\
         let names = names_lock.lock();\n\
         json_response(StatusCode::OK, &Document::new().with(\"total\", \
         &*total).with(\"names\", &*names))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "async function later(req, work) {
                await req.payload.count({ collection: 'posts', req })
                return work()
            }
            const rule = async (req) => {
                let where = {}
                if (req.query.title) where = { title: { equals: req.query.title } }
                return Response.json(await later(req, () => req.payload.find({ collection: 'posts', where })))
            }"
        ),
        "async fn later<'f>(req: &Req, work: impl Fn() -> BoxFuture<'f, Result<Option<Value>>> \
         + Send + Sync + 'f) -> Result<Option<Value>> {\n\
         req.cms.count(Count::new(\"posts\").req(req)).await?;\n\
         work().await\n\
         }\n\
         let mut where_: Option<Value> = Some(json!({}));\n\
         if req.query.prop(\"title\").is_truthy() {\n\
         where_ = Some(Value::from(Document::new().with(\"title\", \
         Document::new().with(\"equals\", req.query.prop(\"title\").or_null()))));\n\
         }\n\
         json_response(StatusCode::OK, &later(&req, || {\n\
         let req = &req;\n\
         let where_ = &where_;\n\
         Box::pin(async move {\n\
         Ok(Some(json!(req.cms.find(Find::new(\"posts\").filter(Where::from(where_.to_object()))).await?)))\n\
         })\n\
         }).await?)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "function twice(work) {
                work(1)
                work(2)
            }
            const rule = ({ data }) => {
                let sum = 0
                twice((at) => {
                    if (at > data.limit) return
                    sum += at
                })
                data.sum = sum
                return data
            }"
        ),
        "fn twice(work: impl Fn(Option<&Value>) -> Option<Value>) {\n\
         work(Some(&json!(1)));\n\
         work(Some(&json!(2)));\n\
         }\n\
         let sum_lock: Common<Option<Value>> = Common::new(Some(json!(0)));\n\
         twice(|at| {\n\
         if at.is_above(args.data.prop(\"limit\")) {\n\
         return None;\n\
         }\n\
         let mut sum = sum_lock.lock();\n\
         *sum = Some(add(&*sum, at));\n\
         None\n\
         });\n\
         let sum_2 = sum_lock.lock();\n\
         args.data.assign(\"sum\", &*sum_2);\n\
         Some(args.data)"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "let calls = 0
            async function later(work) {
                await work()
            }
            const rule = async (req) => {
                await later(async () => {
                    await req.payload.count({ collection: 'posts' })
                    calls += 1
                })
                return Response.json({ calls })
            }"
        ),
        "async fn later<'f>(work: impl Fn() -> BoxFuture<'f, Result<Option<Value>>> + Send + \
         Sync + 'f) -> Result<()> {\n\
         work().await?;\n\
         Ok(())\n\
         }\n\
         later(|| {\n\
         let req = &req;\n\
         Box::pin(async move {\n\
         req.cms.count(Count::new(\"posts\")).await?;\n\
         let mut calls = lock_calls();\n\
         *calls = Some(add(&*calls, 1));\n\
         Ok(None)\n\
         })\n\
         }).await?;\n\
         let calls = lock_calls();\n\
         json_response(StatusCode::OK, &Document::new().with(\"calls\", &*calls))"
    );
}

#[test]
fn lists_wait_for_each_item() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { docs } = await req.payload.find({ collection: 'posts' })
                const names = await Promise.all(docs.map(async (doc) => {
                    const { totalDocs } = await req.payload.count({ collection: 'pages', where: { post: { equals: doc.id } } })
                    return { id: doc.id, totalDocs }
                }))
                const total = await docs.reduce(async (sum, doc) => {
                    const { totalDocs } = await req.payload.count({ collection: 'logs', where: { post: { equals: doc.id } } })
                    return (await sum) + totalDocs
                }, Promise.resolve(0))
                return Response.json({ names, total, last: docs[docs.length - 1] })
            }"
        ),
        "let source = req.cms.find(Find::new(\"posts\")).await?;\n\
         let names = {\n\
         let mut items = Vec::new();\n\
         for doc in &source.docs {\n\
         let source_2 = \
         req.cms.count(Count::new(\"pages\").filter(field(\"post\").equals(doc.prop(\"id\").cloned()))).await?;\n\
         items.push(Value::from(Document::new().with(\"id\", \
         doc.prop(\"id\")).with(\"totalDocs\", source_2.total_docs)));\n\
         }\n\
         Value::Array(items)\n\
         };\n\
         let total = {\n\
         let mut sum: Option<Value> = Some(json!(0));\n\
         for doc_2 in &source.docs {\n\
         sum = run_async(async {\n\
         let source_3 = \
         req.cms.count(Count::new(\"logs\").filter(field(\"post\").equals(doc_2.prop(\"id\").cloned()))).await?;\n\
         Ok(Some(add(&sum, source_3.total_docs)))\n\
         }).await?;\n\
         }\n\
         sum\n\
         };\n\
         json_response(StatusCode::OK, &Document::new().with(\"names\", \
         &names).with(\"total\", &total).with(\"last\", source.docs.last()))"
    );
}

#[test]
fn work_can_have_a_time_limit() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const found = await Promise.race([
                    req.payload.find({ collection: 'posts' }),
                    new Promise((_, reject) => setTimeout(() => reject(new Error('late')), 500)),
                ])
                return Response.json(found)
            }"
        ),
        "let found = within(500, {\n\
         let req = req.clone();\n\
         async move {\n\
         Ok(Some(json!(req.cms.find(Find::new(\"posts\")).await?)))\n\
         }\n\
         }).await?.ok_or_else(|| Error::internal(\"late\").with_name(\"Error\"))?;\n\
         json_response(StatusCode::OK, &found)"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async () => {
                const controller = new AbortController()
                const timer = setTimeout(() => controller.abort(), 8000)
                const response = await fetch('https://example.com/a', { signal: controller.signal })
                clearTimeout(timer)
                return Response.json(await response.json())
            }"
        ),
        "let controller = Aborter::new();\n\
         let timer = {\n\
         let controller = controller.clone();\n\
         set_timeout(8000, async move {\n\
         controller.abort();\n\
         Ok(())\n\
         })\n\
         };\n\
         let response = \
         fetch(Fetch::new(\"https://example.com/a\").signal(&controller)).await?;\n\
         clear_timer(timer);\n\
         json_response(StatusCode::OK, &response.json()?)"
    );
}

#[test]
fn helpers_give_a_response_or_a_value() {
    assert_eq!(
        body(
            &ENDPOINT,
            "async function allowed(req) {
                if (!req.user) return { response: Response.json({ error: 'No user' }, { status: 401 }) }
                const { totalDocs } = await req.payload.count({ collection: 'posts', req })
                return { totalDocs }
            }
            const rule = async (req) => {
                const outcome = await allowed(req)
                if (outcome.response) return outcome.response
                return Response.json({ total: outcome.totalDocs })
            }"
        ),
        "async fn allowed(req: &Req) -> Result<Answer> {\n\
         if req.user.is_none() {\n\
         return Ok(Answer::of(json!({})).and(json_response(StatusCode::UNAUTHORIZED, &json!({ \
         \"error\": \"No user\" }))?));\n\
         }\n\
         let source = req.cms.count(Count::new(\"posts\").req(req)).await?;\n\
         Ok(Answer::of(Value::from(Document::new().with(\"totalDocs\", source.total_docs))))\n\
         }\n\
         let outcome = allowed(&req).await?;\n\
         if let Some(response) = outcome.response {\n\
         return Ok(response);\n\
         }\n\
         json_response(StatusCode::OK, &Document::new().with(\"total\", \
         outcome.value.prop(\"totalDocs\")))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const headers = new Headers({ 'Content-Type': 'text/csv' })
                if (req.query.name) headers.set('Content-Disposition', `attachment; filename=\"${req.query.name}\"`)
                return new Response('a,b', { headers })
            }"
        ),
        "let mut headers = headers(json!({ \"Content-Type\": \"text/csv\" }))?;\n\
         if req.query.prop(\"name\").is_truthy() {\n\
         headers.set_header(\"Content-Disposition\", format!(\"attachment; \
         filename=\\\"{}\\\"\", req.query.prop(\"name\").to_text()))?;\n\
         }\n\
         text_response(StatusCode::OK, \"a,b\").with_headers(&headers)"
    );
}

#[test]
fn sets_and_maps_go_through_helpers() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "function count(counts, name) {
                counts.set(name, (counts.get(name) ?? 0) + 1)
            }
            function namesIn(items) {
                const names = new Set()
                for (const item of items) names.add(item.name)
                return names
            }
            const rule = ({ data }) => {
                const counts = new Map()
                for (const item of data.items) count(counts, item.name)
                data.counts = Object.fromEntries(counts)
                data.names = [...namesIn(data.items)]
                return data
            }"
        ),
        "fn count(counts: &mut Map, name: Option<&Value>) {\n\
         let value = add(counts.get(name).defined_or(0), 1);\n\
         counts.set(name, value);\n\
         }\n\
         fn names_in(items: Option<&Value>) -> Set {\n\
         let mut names = Set::default();\n\
         for item in items.each().iter() {\n\
         names.add(item.prop(\"name\"));\n\
         }\n\
         names\n\
         }\n\
         let mut counts = Map::default();\n\
         for item in args.data.prop(\"items\").each().iter() {\n\
         count(&mut counts, item.prop(\"name\"));\n\
         }\n\
         args.data.assign(\"counts\", from_entries(counts.entries()));\n\
         let value = names_in(args.data.prop(\"items\")).values();\n\
         args.data.assign(\"names\", value);\n\
         Some(args.data)"
    );
}

#[test]
fn makers_of_functions_are_followed() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const makeLabel = (prefix) => ({ of: (text) => `${prefix}: ${text}` })
            const rule = ({ data }) => {
                const label = makeLabel('Own')
                data.label = label.of(data.name)
                return data
            }"
        ),
        "let value = format!(\"Own: {}\", args.data.prop(\"name\").to_text());\n\
         args.data.assign(\"label\", value);\n\
         Some(args.data)"
    );
}

#[test]
fn the_case_of_a_text_can_follow_a_language() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value, req }) => value.toLocaleUpperCase('de-CH') + value.toLocaleLowerCase(req.locale)"
        ),
        "Some(add(args.value.upper_case(), args.value.lower_case_in(&args.req.locale)))"
    );
}

#[test]
fn functions_are_called_where_they_are_written() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const kind = (() => {
                    if (req.query.a) return 'a'
                    return 'b'
                })()
                const total = await (async (min) => {
                    const { totalDocs } = await req.payload.count({ collection: 'posts' })
                    return Math.max(totalDocs, min)
                })(3)
                void (async () => {
                    await req.payload.create({ collection: 'logs', data: { kind } })
                })()
                return Response.json({ kind, total })
            }"
        ),
        "let kind = run(|| {\n\
         if req.query.prop(\"a\").is_truthy() {\n\
         return Some(Value::from(\"a\"));\n\
         }\n\
         Some(Value::from(\"b\"))\n\
         });\n\
         let total = run_async(async {\n\
         let source = req.cms.count(Count::new(\"posts\")).await?;\n\
         Ok(largest([(source.total_docs as f64), 3.0]).to_json())\n\
         }).await?;\n\
         {\n\
         let kind = kind.clone();\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         req.cms.create(Create::new(\"logs\", Document::new().with(\"kind\", &kind))).await?;\n\
         Ok(())\n\
         });\n\
         }\n\
         json_response(StatusCode::OK, &Document::new().with(\"kind\", &kind).with(\"total\", \
         &total))"
    );
}

#[test]
fn work_in_the_background_owns_what_a_helper_was_given() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const start = (payload, queue) => {
                void payload.jobs
                    .run({ queue })
                    .catch((err) => payload.logger.error({ err, queue }, 'failed'))
            }
            const rule = async (req) => {
                start(req.payload, req.query.queue)
                return Response.json({})
            }"
        ),
        "fn start(cms: &Cms, queue: Option<&Value>) {\n\
         {\n\
         let cms = cms.clone();\n\
         let queue = queue.cloned();\n\
         in_background(async move {\n\
         let queue = queue.as_ref();\n\
         if let Err(err) = cms.run(RunJobs::new().queue(queue.to_text())).await {\n\
         log::error(format!(\"{} failed\", log::text(Document::new().with(\"err\", \
         err.error_text()).with(\"queue\", queue))));\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         }\n\
         start(&req.cms, req.query.prop(\"queue\"));\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn endless_loops_end_a_function() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                for (let page = 1; ; page++) {
                    const { docs, hasNextPage } = await req.payload.find({ collection: 'posts', page })
                    for (const doc of docs) {
                        if (!doc.title) break
                    }
                    if (!hasNextPage) return Response.json({ page })
                }
            }"
        ),
        "let mut page: Option<Value> = Some(json!(1));\n\
         loop {\n\
         let source = req.cms.find(Find::new(\"posts\").when_some(count_of(&page), |query, \
         own| query.page(own))).await?;\n\
         for doc in &source.docs {\n\
         if !doc.prop(\"title\").is_truthy() {\n\
         break;\n\
         }\n\
         }\n\
         if !source.info.has_next_page {\n\
         return json_response(StatusCode::OK, &Document::new().with(\"page\", &page));\n\
         }\n\
         page = Some(add(&page, 1));\n\
         }"
    );
}

#[test]
fn a_text_that_was_passed_on_is_used_again() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const save = async (req, key) => req.payload.create({ collection: 'keys', data: { key }, req })
            const rule = async (req) => {
                const key = `key-${req.query.name}`
                const row = await save(req, key)
                return Response.json({ key, updatedAt: row.updatedAt })
            }"
        ),
        "async fn save(req: &Req, key: Option<&Value>) -> Result<Option<Value>> {\n\
         Ok(Some(Value::from(req.cms.create(Create::new(\"keys\", \
         Document::new().with(\"key\", key)).req(req)).await?)))\n\
         }\n\
         let key = format!(\"key-{}\", req.query.prop(\"name\").to_text());\n\
         let row = save(&req, Some(&Value::from(key.clone()))).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"key\", \
         &key).with(\"updatedAt\", row.prop(\"updatedAt\")))"
    );
}

#[test]
fn values_in_a_loop_are_kept_for_the_next_round() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { sql } from '@payloadcms/db-postgres'
            const idOf = (value) => (value && typeof value === 'object' ? value.id : value)
            const rule = async (req) => {
                const now = new Date().toISOString()
                const id = idOf(req.query.id)
                for (let round = 0; round < 3; round++) {
                    await req.payload.db.drizzle.execute(
                        sql`DELETE FROM keys WHERE updated_at < ${now} AND parent = ${id}`)
                }
                return Response.json({})
            }"
        ),
        "fn id_of(value: Option<&Value>) -> Option<Value> {\n\
         if value.is_truthy() && value.type_of() == \"object\" { value.prop(\"id\").cloned() } \
         else { value.cloned() }\n\
         }\n\
         let now = now_iso();\n\
         let id = id_of(req.query.prop(\"id\"));\n\
         for _ in 0..3 {\n\
         req.cms.drizzle().execute(sql(\"DELETE FROM keys WHERE updated_at < $1 AND parent = \
         $2\", [Some(Value::from(now.clone())), id.clone()])).await?;\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn a_variable_that_starts_with_another_one_leaves_it_as_it_is() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const idOf = (value) => (value && typeof value === 'object' ? value.id : (value ?? null))
            const rule = async (req) => {
                const target = idOf(req.query.parent)
                let own = target
                while (own !== null) {
                    const page = await req.payload.findByID({ collection: 'pages', id: own })
                    own = idOf(page.parent)
                }
                return Response.json({ target })
            }"
        ),
        "fn id_of(value: Option<&Value>) -> Option<Value> {\n\
         if value.is_truthy() && value.type_of() == \"object\" { value.prop(\"id\").cloned() } \
         else { value.defined_or(Value::Null) }\n\
         }\n\
         let target = id_of(req.query.prop(\"parent\"));\n\
         let mut own: Option<Value> = target.clone();\n\
         while !own.is_null() {\n\
         let page = req.cms.find_by_id(FindById::new(\"pages\", own.to_id())).await?;\n\
         own = id_of(page.prop(\"parent\"));\n\
         }\n\
         json_response(StatusCode::OK, &Document::new().with(\"target\", &target))"
    );
}

#[test]
fn a_text_of_the_config_is_passed_on() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const linkOf = (route, key) => {
                const link = `${route}/${key}`
                return { link, size: link.length }
            }
            const rule = async (req) => Response.json({ ...linkOf(req.payload.config.routes.api, req.query.key) })"
        ),
        "fn link_of(route: Option<&Value>, key: Option<&Value>) -> Option<Value> {\n\
         let link = format!(\"{}/{}\", route.to_text(), key.to_text());\n\
         Some(Value::from(Document::new().with(\"link\", &link).with(\"size\", \
         link.length())))\n\
         }\n\
         json_response(StatusCode::OK, \
         &Document::new().with_all(link_of(Some(&Value::from(req.cms.config.routes.api.clone())), \
         req.query.prop(\"key\"))))"
    );
}

#[test]
fn an_address_that_was_made_in_a_try_can_change() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = ({ value }) => {
                let url
                try {
                    url = new URL(value)
                } catch {
                    return value
                }
                url.pathname = '/embed'
                return url.toString()
            }"
        ),
        "let Ok(mut url) = Url::new(&args.value) else {\n\
         return args.value;\n\
         };\n\
         url.set_pathname(\"/embed\");\n\
         Some(Value::from(url.to_string()))"
    );
}

#[test]
fn a_function_that_is_translated_again_borrows_a_lock_once() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const each = async (work) => {
                for (const at of [1, 2]) await work(at)
            }
            const save = async (req, key) => req.payload.create({ collection: 'keys', data: { key }, req })
            const rule = async (req) => {
                const names = []
                const key = `key-${req.query.name}`
                for (const round of [1, 2]) {
                    await save(req, key)
                    await each(async (at) => {
                        names.push({ at, key, round })
                    })
                }
                return Response.json({ names })
            }"
        ),
        "async fn each<'f>(work: impl Fn(Option<Value>) -> BoxFuture<'f, \
         Result<Option<Value>>> + Send + Sync + 'f) -> Result<()> {\n\
         for at in json!([1, 2]).each().iter() {\n\
         work(at.to_json()).await?;\n\
         }\n\
         Ok(())\n\
         }\n\
         async fn save(req: &Req, key: Option<&Value>) -> Result<Option<Value>> {\n\
         Ok(Some(Value::from(req.cms.create(Create::new(\"keys\", \
         Document::new().with(\"key\", key)).req(req)).await?)))\n\
         }\n\
         let names_lock: Common<Option<Value>> = Common::new(Some(json!([])));\n\
         let key = format!(\"key-{}\", req.query.prop(\"name\").to_text());\n\
         for round in json!([1, 2]).each().iter() {\n\
         save(&req, Some(&Value::from(key.clone()))).await?;\n\
         each(|at| {\n\
         let names_lock = &names_lock;\n\
         let key = &key;\n\
         let round = &round;\n\
         Box::pin(async move {\n\
         let mut names = names_lock.lock();\n\
         names.append(Document::new().with(\"at\", &at).with(\"key\", key).with(\"round\", \
         round));\n\
         Ok(None)\n\
         })\n\
         }).await?;\n\
         }\n\
         let names = names_lock.lock();\n\
         json_response(StatusCode::OK, &Document::new().with(\"names\", &*names))"
    );
}

#[test]
fn background_work_in_background_work_owns_an_error() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                try {
                    await req.payload.create({ collection: 'keys', data: {} })
                } catch (error) {
                    setTimeout(() => {
                        void req.payload.sendEmail({ to: 'a@example.com', subject: error.message })
                    }, 100)
                    throw error
                }
                return Response.json({})
            }"
        ),
        "if let Err(error) = run_async(async {\n\
         req.cms.create(Create::new(\"keys\", Document::new())).await?;\n\
         Ok(())\n\
         }).await {\n\
         {\n\
         let error = error.rethrown();\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         sleep(100).await;\n\
         {\n\
         let error = error.rethrown();\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         req.cms.send_email(EmailMessage::default().to([\"a@example.com\"]).subject(error.message.to_string())).await?;\n\
         Ok(())\n\
         });\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         return Err(error);\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn the_reason_is_what_a_helper_was_given() {
    assert_eq!(
        reason(
            &ENDPOINT,
            "const save = async (req, title) => {
                const doc = await req.payload.create({ collection: 'posts', data: { title } })
                return doc.id
            }
            const rule = async (req) => {
                const url = new URL(req.url)
                await save(req, url.fragment)
                return Response.json({})
            }"
        ),
        "reads `fragment`"
    );
}

#[test]
fn large_numbers_have_a_type() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const at = new Date(1_700_000_000_000)
                const most = req.query.most ?? 5_000_000_000
                return Response.json({ at: at.toISOString(), most, least: 2 })
            }"
        ),
        "let at = time_of(1700000000000_i64);\n\
         let most = req.query.prop(\"most\").defined_or(5000000000_i64);\n\
         json_response(StatusCode::OK, &Document::new().with(\"at\", \
         valid_iso_date(at)?).with(\"most\", &most).with(\"least\", 2))"
    );
}

#[test]
fn work_can_wait_until_a_transaction_ends() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const afterwards = (req, work) => {
                const started = Date.now()
                const look = () => {
                    if (req.transactionID && Date.now() - started < 9000) {
                        setTimeout(look, 25).unref?.()
                        return
                    }
                    work()
                }
                setTimeout(look, 25).unref?.()
            }
            const rule = (req) => {
                afterwards(req, () => {
                    void req.payload.sendEmail({ to: 'a@b.ch', subject: 'Saved' })
                })
                return Response.json({})
            }"
        ),
        "fn afterwards(req: &Req, work: impl Future<Output = Result<()>> + Send + 'static) {\n\
         let started = now_ms();\n\
         {\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         sleep(25).await;\n\
         loop {\n\
         if open_transaction(&req).is_some() && (now_ms() - started) < 9000.0 {\n\
         sleep(25).await;\n\
         continue;\n\
         }\n\
         work.await?;\n\
         break;\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         }\n\
         afterwards(&req, {\n\
         let req = req.clone();\n\
         async move {\n\
         {\n\
         let req = req.clone();\n\
         in_background(async move {\n\
         req.cms.send_email(EmailMessage::default().to([\"a@b.ch\"]).subject(\"Saved\")).await?;\n\
         Ok(())\n\
         });\n\
         }\n\
         Ok(())\n\
         }\n\
         });\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn a_helper_can_do_without_a_request() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import type { BasePayload, PayloadRequest } from 'payload'
            const count = async (payload: BasePayload, name: string, req?: PayloadRequest) => {
                let found: { totalDocs: number }
                try {
                    found = await payload.count({ collection: 'posts', where: { name: { equals: name } }, req })
                } catch (error) {
                    if (!(await req?.transactionID)) return 0
                    throw error
                }
                return found.totalDocs
            }
            const rule = async (req) => {
                const one = await count(req.payload, 'a')
                return Response.json({ one, two: await count(req.payload, 'b', req) })
            }"
        ),
        "async fn count(cms: &Cms, name: Option<&Value>) -> Result<Option<Value>> {\n\
         let found = match \
         cms.count(Count::new(\"posts\").filter(field(\"name\").equals(name.cloned()))).await \
         {\n\
         Ok(found) => found,\n\
         Err(_) => {\n\
         return Ok(Some(json!(0)));\n\
         }\n\
         };\n\
         Ok(Some(Value::from(found.total_docs)))\n\
         }\n\
         async fn count(cms: &Cms, name: Option<&Value>, req: &Req) -> Result<Option<Value>> {\n\
         let found = match \
         cms.count(Count::new(\"posts\").filter(field(\"name\").equals(name.cloned())).req(req)).await \
         {\n\
         Ok(found) => found,\n\
         Err(error) => {\n\
         if req.transaction.is_none() {\n\
         return Ok(Some(json!(0)));\n\
         }\n\
         return Err(error);\n\
         }\n\
         };\n\
         Ok(Some(Value::from(found.total_docs)))\n\
         }\n\
         let one = count(&req.cms, Some(&Value::from(\"a\"))).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"one\", &one).with(\"two\", \
         count(&req.cms, Some(&Value::from(\"b\")), &req).await?))"
    );
}

#[test]
fn the_arguments_of_an_operation_get_new_data() {
    assert_eq!(
        body(
            &BEFORE_OPERATION,
            "const rule = ({ args, operation }) => {
                if (operation !== 'create') return args
                return { ...args, data: { ...args.data, title: 'x' }, overrideAccess: true }
            }"
        ),
        "if args.operation != HookOperation::Create {\n\
         return Ok(None);\n\
         }\n\
         let data = Document::new().with_all(args.args.data_ref()).with(\"title\", \"x\");\n\
         Ok(Some(args.args.with_data_of(data).with_arg(\"overrideAccess\", true)?))"
    );
}

#[test]
fn breadcrumbs_and_parts_of_the_config_are_ported() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import * as Sentry from '@sentry/nextjs'
            const rule = (req) => {
                Sentry.addBreadcrumb({ category: 'shop', message: 'opened', data: { id: req.query.id } })
                const { admin, custom } = req.payload.config
                return Response.json({ shop: custom?.shop, user: admin.user })
            }"
        ),
        "add_breadcrumb(Document::new().with(\"category\", \"shop\").with(\"message\", \
         \"opened\").with(\"data\", Document::new().with(\"id\", req.query.prop(\"id\"))));\n\
         json_response(StatusCode::OK, &Document::new().with(\"shop\", \
         part_of(&req.cms.config.custom).prop(\"shop\")).with(\"user\", \
         part_of(&req.cms.config.admin).prop(\"user\")))"
    );
}

#[test]
fn parts_of_the_address_of_a_request_are_read() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = (req) => {
                const url = new URL(req.url)
                const next = new URL(req.url)
                next.pathname = '/login'
                next.searchParams.delete('page')
                return Response.json({ host: url.host, origin: url.origin, next: next.toString() })
            }"
        ),
        "let mut next = request_url(&req)?;\n\
         next.set_pathname(\"/login\");\n\
         next.delete_param(\"page\");\n\
         json_response(StatusCode::OK, &Document::new().with(\"host\", \
         request_url(&req)?.host()).with(\"origin\", \
         request_url(&req)?.origin()).with(\"next\", next.to_string()))"
    );
}

#[test]
fn queries_are_kept_in_variables() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { sql } from '@payloadcms/db-postgres'
            const rule = async (req) => {
                let query = sql`SELECT * FROM posts`
                if (req.query.id) query = sql`${query} WHERE id = ${Number(req.query.id)}`
                const { rows } = await req.payload.db.drizzle.execute(query)
                const { rowCount } = await req.payload.db.pool.query('SELECT $1', [req.query.name])
                return Response.json({ rowCount, rows })
            }"
        ),
        "let mut query: Sql = sql(\"SELECT * FROM posts\", []);\n\
         if req.query.prop(\"id\").is_truthy() {\n\
         query = sql(\"\", []).then(query.clone()).then(sql(\" WHERE id = $1\", \
         [sql_number(req.query.prop(\"id\").to_number())]));\n\
         }\n\
         let source = req.cms.drizzle().execute(query.clone()).await?;\n\
         let source_2 = req.cms.drizzle().query(\"SELECT $1\", \
         json!([req.query.prop(\"name\").cloned()])).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"rowCount\", \
         source_2.prop(\"rowCount\")).with(\"rows\", source.prop(\"rows\")))"
    );
}

#[test]
fn a_list_that_shrinks_in_a_loop_stays_by_hand() {
    let shrinking = "const rule = ({ data }) => {
        data.items.forEach((item, index) => {
            if (!item.name) data.items.splice(index, 1)
        })
        return data
    }";
    assert_eq!(
        reason(&BEFORE_CHANGE, shrinking),
        "changes a list while it loops over it"
    );
    let shifted = "const rule = ({ data }) => {
        const queue = [...data.items]
        const first = queue[0]
        queue.shift()
        first.name = 'x'
        return { first, queue }
    }";
    assert_eq!(reason(&BEFORE_CHANGE, shifted), KEPT);
}

#[test]
fn a_change_of_a_copy_does_not_get_lost() {
    for lines in [
        "let own = {}; if (data.meta) own = data.meta; own.x = 1; return data",
        "const own = { ...data }; own.meta.x = 1; return data",
        "const own = Object.assign({}, data); own.meta.x = 1; return data",
        "const { name, ...rest } = data; rest.meta.x = 1; return data",
        "const own = data.items.slice(); own[0].x = 1; return data",
        "const own = [...data.items, { id: 5 }]; for (const item of own) item.x = 1; return data",
        "const own = new Map(data.items.map((item) => [item.id, item])); own.get(1).x = 1; return data",
        "const own = Object.fromEntries(data.items.map((item) => [item.id, item])); own.a.x = 1; return data",
        "const own = data.items.filter((item) => item.x); own.forEach((item) => { item.y = 1 }); return data",
        "let node = data.tree; while (node.next) { node.seen = true; node = node.next } return data",
        "let list = data.list ?? []; list.push(1); if (data.x) list = []; return { ...data, size: list.length }",
    ] {
        let rule = format!("const rule = ({{ data }}) => {{ {lines} }}");
        assert_eq!(reason(&BEFORE_CHANGE, &rule), KEPT, "{lines}");
    }
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => { let { meta } = data; meta = meta ?? {}; meta.x = 1; return data }"
        ),
        "changes a value after it was stored"
    );
    for (helper, lines) in [
        (
            "(list, x) => { list = list ?? []; list.push(x) }",
            "helper(data.tags, 1); return data",
        ),
        (
            "(data) => { const own = { ...data }; own.meta.x = 1 }",
            "helper(data); return data",
        ),
        (
            "(data) => ({ meta: data.meta })",
            "const own = helper(data); own.meta.x = 1; return data",
        ),
        (
            "async (data) => data.meta",
            "const own = await helper(data); own.x = 1; return data",
        ),
    ] {
        let rule =
            format!("const helper = {helper}\nconst rule = async ({{ data }}) => {{ {lines} }}");
        assert_eq!(reason(&BEFORE_CHANGE, &rule), KEPT, "{helper} {lines}");
    }
}

#[test]
fn a_copy_is_not_read_after_its_original_changed() {
    for lines in [
        "const first = data.items[0]; data.items[0].x = 1; return { first }",
        "const own = { ...data }; data.meta.x = 1; return { own }",
        "const { name, ...rest } = data; data.meta.x = 1; return rest",
        "const own = data.items.filter((item) => item.x); data.items.forEach((item) => { item.y = 1 }); return { own }",
        "const own = new Map(data.items.map((item) => [item.id, item])); for (const item of data.items) item.x = 1; return own.get(1)",
        "const own = data.items.map((item) => ({ item })); data.items[0].x = 1; return { own }",
        "let list = data.lines; data.lines.push(1); list = list.slice(); return { list }",
        "let best = data.items[0]; for (const item of data.items) { item.sum = item.a + 1; if (item.sum > best.sum) best = item } return { best }",
    ] {
        let rule = format!("const rule = ({{ data }}) => {{ {lines} }}");
        let reason = reason(&BEFORE_CHANGE, &rule);
        assert!(reason.ends_with("` after it changed"), "{lines}: {reason}");
    }
}

#[test]
fn a_variable_that_is_given_back_may_change() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                let lines = data.lines ?? []
                lines = lines.filter((line) => line.on)
                lines.push({ on: true })
                data.lines = lines
                return data
            }"
        ),
        "let mut lines: Option<Value> = args.data.prop(\"lines\").defined_or(json!([]));\n\
         lines = lines.list().map(|items| items.iter().filter(|line| \
         line.prop(\"on\").is_truthy()).cloned().collect::<Value>());\n\
         lines.append(json!({ \"on\": true }));\n\
         args.data.assign(\"lines\", &lines);\n\
         Some(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const { ids } = JSON.parse(data.text)
                ids.push(data.id)
                const own = Object.assign({}, data.meta, { ids })
                own.size = ids.length
                return { ...data, own }
            }"
        ),
        "let source = parse_json(args.data.prop(\"text\"))?;\n\
         let mut ids: Option<Value> = source.prop(\"ids\").cloned();\n\
         ids.append(args.data.prop(\"id\"));\n\
         let mut own = \
         Document::new().with_all(args.data.prop(\"meta\")).with_all_of(Document::new().with(\"ids\", \
         &ids), &[\"ids\"]);\n\
         own.assign(\"size\", ids.length());\n\
         Ok(Some(args.data.with(\"own\", &own)))"
    );
}

#[test]
fn objects_are_only_compared_where_they_are() {
    for lines in [
        "const last = data.items.at(-1); return data.items.map((item) => ({ id: item.id, last: item === last }))",
        "const main = data.items.find((item) => item.main); return data.items.filter((item) => item !== main)",
        "const picked = data.items.filter((item) => item.main); return data.items.filter((item) => !picked.includes(item))",
        "const main = data.items.find((item) => item.main); return data.items.indexOf(main)",
        "let best = null; for (const item of data.items) if (!best || item.x > best.x) best = item; return data.items.filter((item) => item !== best)",
    ] {
        let rule = format!("const rule = ({{ data }}) => {{ {lines} }}");
        let reason = reason(&BEFORE_CHANGE, &rule);
        assert_eq!(reason, "compares two copies of an object", "{lines}");
    }
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const first = data.items[0]
                const tag = data.tags.at(-1)
                return {
                    ...data,
                    items: data.items.filter((item) => item !== first && item.on),
                    tags: data.tags.filter((own, at) => own !== tag && data.tags.indexOf(own) === at),
                    isSame: data.author === data.editor,
                }
            }"
        ),
        "let first = args.data.prop(\"items\").prop(0);\n\
         let tag = args.data.prop(\"tags\").at(-1);\n\
         Some(args.data.clone().with(\"items\", args.data.prop(\"items\").list().map(|items| \
         items.iter().filter(|item| !item.is(first) && \
         item.prop(\"on\").is_truthy()).cloned().collect::<Value>())).with(\"tags\", \
         args.data.prop(\"tags\").list().map(|items| items.iter().zip(0i64..).filter(|&(own, \
         at)| !own.is(&tag) && args.data.prop(\"tags\").index_of(own).is(at)).map(|(own, _)| \
         own).cloned().collect::<Value>())).with(\"isSame\", \
         args.data.prop(\"author\").is(args.data.prop(\"editor\"))))"
    );
}

#[test]
fn a_place_is_not_a_part_of_another_place() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const pages = [{ items: [] }]
                const { items } = data
                for (const item of items) {
                    if (pages.at(-1).items.length > 1) pages.push({ items: [] })
                    pages.at(-1).items.push(item)
                }
                return { pages }
            }"
        ),
        "let mut pages: Option<Value> = Some(json!([{ \"items\": [] }]));\n\
         for item in args.data.prop(\"items\").each().iter() {\n\
         if pages.at(-1).prop(\"items\").length().to_number() > 1.0 {\n\
         pages.append(json!({ \"items\": [] }));\n\
         }\n\
         pages.append_at(&[&(pages.length().to_number() - 1.0).to_string(), \"items\"], item);\n\
         }\n\
         Some(Document::new().with(\"pages\", &pages))"
    );
}

#[test]
fn a_copy_of_a_request_has_its_own_user() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const write = async (req, action) => {
                await req.payload.create({ collection: 'log', data: { action, by: req.user?.id ?? null }, req })
            }
            const rule = async (req) => {
                const { user } = await req.json()
                await write({ ...req, user: { ...user, collection: 'users' } }, 'login')
                const quiet = { ...req, context: { ...req.context, quiet: true }, locale: 'de' }
                await write(quiet, 'again')
                return Response.json({})
            }"
        ),
        "let source = read_json(&req).await?;\n\
         {\n\
         let req_2 = request_copy(&req).with(|parts| {\n\
         parts.user = \
         Some(Document::new().with_all(source.prop(\"user\")).with(\"collection\", \
         \"users\").into());\n\
         });\n\
         req_2.cms.create(Create::new(\"log\", Document::new().with(\"action\", \
         \"login\").with(\"by\", \
         req_2.user.prop(\"id\").defined_or(Value::Null))).req(&req_2)).await?;\n\
         }\n\
         let quiet = request_copy(&req).with(|parts| {\n\
         parts.context = context_of(req.context.to_document().with(\"quiet\", true));\n\
         parts.locale = Some(\"de\".into());\n\
         });\n\
         quiet.cms.create(Create::new(\"log\", Document::new().with(\"action\", \
         \"again\").with(\"by\", \
         quiet.user.prop(\"id\").defined_or(Value::Null))).req(&quiet)).await?;\n\
         json_response(StatusCode::OK, &json!({}))"
    );
    assert_eq!(
        reason(
            &ENDPOINT,
            "const rule = async (req) => {
                const own = { user: null, ...req }
                await req.payload.create({ collection: 'log', data: {}, req: own })
                return Response.json({})
            }"
        ),
        "computes the request"
    );
}

#[test]
fn values_are_kept_for_a_request() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const seen = new WeakSet()
            const totals = new WeakMap()
            const rule = async (req) => {
                if (seen.has(req)) return Response.json({ total: totals.get(req) ?? 0 })
                seen.add(req)
                const live = await req.payload.db.findGlobal({ slug: 'shop', locale: req.locale, req })
                const { docs, totalDocs } = await req.payload.db.find({
                    collection: 'posts', where: { open: { equals: true } }, limit: 5, req,
                })
                totals.set(req, totalDocs)
                await req.payload.db.updateOne({ collection: 'posts', id: docs[0].id, data: { open: false }, req })
                return Response.json({ live })
            }"
        ),
        "if req.marks.get(\"rule#seen\").is_some() {\n\
         return json_response(StatusCode::OK, &Document::new().with(\"total\", \
         req.marks.get(\"rule#totals\").defined_or(0)));\n\
         }\n\
         req.marks.set(\"rule#seen\", true);\n\
         let live = req.cms.db.find_global(&db_context(Some(&req)), \
         cargohold::db::FindGlobal::new(\"shop\").when_some(req.locale.string(), |query, own| \
         query.locale(own))).await?;\n\
         let source = req.cms.db.find(&db_context(Some(&req)), \
         cargohold::db::Find::new(\"posts\").filter(field(\"open\").equals(true)).limit(5)).await?;\n\
         req.marks.set(\"rule#totals\", source.info.total_docs);\n\
         req.cms.db.update_one(&db_context(Some(&req)), \
         cargohold::db::UpdateOne::new(\"posts\", document! { \"open\": false \
         }).id(source.docs.first().prop(\"id\").to_id())).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"live\", &live))"
    );
    assert_eq!(
        reason(
            &ENDPOINT,
            "const names = new WeakMap()
            const rule = async (req) => {
                const { user } = await req.json()
                names.set(user, user.name)
                return Response.json({})
            }"
        ),
        "keeps values for something else than a request"
    );
}

#[test]
fn an_error_is_read_like_a_value() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import * as Sentry from '@sentry/nextjs'
            const rootOf = (error) => {
                let current = error
                while (current && !current.code) current = current.cause
                return current
            }
            const important = (error) => {
                if (error.status < 500) return undefined
                return error.name === 'SaveError' ? error.cause ?? error : error
            }
            const rule = async (req) => {
                try {
                    await req.payload.delete({ collection: 'posts', id: 1 })
                } catch (error) {
                    const found = important(error)
                    if (found !== undefined) Sentry.captureException(found, { tags: { area: 'posts' } })
                    return Response.json({ code: rootOf(error)?.code ?? null })
                }
                return Response.json({})
            }"
        ),
        "fn root_of(error: Option<&Value>) -> Option<Value> {\n\
         let mut current: Option<Value> = error.cloned();\n\
         while current.is_truthy() && !current.prop(\"code\").is_truthy() {\n\
         current = current.prop(\"cause\").cloned();\n\
         }\n\
         current\n\
         }\n\
         fn important(error: Option<&Value>) -> Option<Value> {\n\
         if error.prop(\"status\").to_number() < 500.0 {\n\
         return None;\n\
         }\n\
         if error.prop(\"name\").is(\"SaveError\") { error.prop(\"cause\").defined_or(error) } \
         else { error.cloned() }\n\
         }\n\
         if let Err(error) = run_async(async {\n\
         req.cms.delete_by_id(DeleteById::new(\"posts\", 1_i64)).await?;\n\
         Ok(())\n\
         }).await {\n\
         let found = important(error.error_value().as_ref());\n\
         if !found.is_undefined() {\n\
         capture_value(&found, json!({ \"tags\": { \"area\": \"posts\" } }));\n\
         }\n\
         return json_response(StatusCode::OK, &Document::new().with(\"code\", \
         root_of(error.error_value().as_ref()).prop(\"code\").defined_or(Value::Null)));\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn causes_of_an_error_are_followed() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const lastOf = (error) => {
                let current = error
                do {
                    const { cause: next, code } = current
                    if (code) return code
                    current = next
                } while (current)
                return null
            }
            const namesOf = (error) => (error ? [error.name, ...namesOf(error.cause)] : [])
            const rule = async (req) => {
                try {
                    await req.payload.delete({ collection: 'posts', id: 1 })
                } catch (error) {
                    if (!lastOf(error)) throw error
                    return Response.json({ names: namesOf(error) })
                }
                return Response.json({})
            }"
        ),
        "fn last_of(error: Option<&Value>) -> Option<Value> {\n\
         let mut current: Option<Value> = error.cloned();\n\
         loop {\n\
         let source = current.clone();\n\
         if source.prop(\"code\").is_truthy() {\n\
         return source.prop(\"code\").cloned();\n\
         }\n\
         current = source.prop(\"cause\").cloned();\n\
         if !current.is_truthy() {\n\
         break;\n\
         }\n\
         }\n\
         Some(Value::Null)\n\
         }\n\
         fn names_of(error: Option<&Value>) -> Option<Value> {\n\
         if error.is_truthy() { Some(join_lists([Some(json!([error.prop(\"name\").cloned()])), \
         names_of(error.prop(\"cause\"))])) } else { Some(json!([])) }\n\
         }\n\
         if let Err(error) = run_async(async {\n\
         req.cms.delete_by_id(DeleteById::new(\"posts\", 1_i64)).await?;\n\
         Ok(())\n\
         }).await {\n\
         if !last_of(error.error_value().as_ref()).is_truthy() {\n\
         return Err(error);\n\
         }\n\
         return json_response(StatusCode::OK, &Document::new().with(\"names\", \
         names_of(error.error_value().as_ref())));\n\
         }\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn a_function_calls_itself_only_when_needed() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const next = { b: 'a', c: 'b' }
            const known = { a: 1 }
            const find = (key) => known[key] ?? find(next[key])
            const isLeft = (place) => place > 1 && isRight(place - 1) || place
            const isRight = (place) => place > 1 && isLeft(place - 1) || null
            const rule = ({ data }) => {
                data.found = find(data.key)
                data.side = isLeft(data.place)
                return data
            }"
        ),
        "fn find(key: Option<&Value>) -> Option<Value> {\n\
         match json!({ \"a\": 1 }).prop(&key.to_text()).cloned() {\n\
         value if !value.is_nullish() => value,\n\
         _ => find(json!({ \"b\": \"a\", \"c\": \"b\" \
         }).prop(&key.to_text()).cloned().as_ref()),\n\
         }\n\
         }\n\
         fn is_left(place: Option<&Value>) -> Option<Value> {\n\
         (match Some(Value::from(place.to_number() > 1.0)) {\n\
         value if value.is_truthy() => is_right((place.to_number() - 1.0).to_json().as_ref()),\n\
         value => value,\n\
         }).truthy_or(place)\n\
         }\n\
         fn is_right(place: Option<&Value>) -> Option<Value> {\n\
         (match Some(Value::from(place.kept_number().to_number() > 1.0)) {\n\
         value if value.is_truthy() => is_left(\
         (place.kept_number().to_number() - 1.0).to_json().as_ref()),\n\
         value => value,\n\
         }).truthy_or(Value::Null)\n\
         }\n\
         let value = find(args.data.prop(\"key\"));\n\
         args.data.assign(\"found\", value);\n\
         let value = is_left(args.data.prop(\"place\"));\n\
         args.data.assign(\"side\", value);\n\
         Some(args.data)"
    );
}

#[test]
fn a_log_has_its_own_functions() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const logFor = (payload, area) => {
                const at = (level) => (parts, text) => payload.logger[level]({ area, ...parts }, text)
                return { info: at('info'), warn: at('warn') }
            }
            const rule = async (req) => {
                const log = logFor(req.payload, 'shop')
                log.info({ count: 2 }, 'opened')
                logFor(req.payload, 'cart').warn({}, 'empty')
                return Response.json({})
            }"
        ),
        "log::info(format!(\"{} opened\", log::text(Document::new().with(\"area\", \
         \"shop\").with_all(json!({ \"count\": 2 })))));\n\
         log::warn(format!(\"{} empty\", log::text(Document::new().with(\"area\", \
         \"cart\").with_all(json!({})))));\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn tables_and_kept_values_of_the_database_are_read() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { payload } = req
                const { tables } = payload.db
                const names = []
                for (const { slug } of payload.config.collections) {
                    if (tables && !tables[slug]) continue
                    names.push(slug)
                }
                const last = await payload.kv.get('last')
                await payload.kv.set('last', { names })
                if (await payload.kv.has('old')) await payload.kv.delete('old')
                return Response.json({ last: last?.names ?? null })
            }"
        ),
        "let mut names: Option<Value> = Some(json!([]));\n\
         for item in listed_collections(&req.cms.config).each().iter() {\n\
         if !table_exists(&req.cms, item.prop(\"slug\")).await? {\n\
         continue;\n\
         }\n\
         names.append(item.prop(\"slug\"));\n\
         }\n\
         let last = req.cms.kv.get(\"last\").await?.defined_or(Value::Null);\n\
         req.cms.kv.set(\"last\", Value::from(Document::new().with(\"names\", \
         &names))).await?;\n\
         if req.cms.kv.has(\"old\").await? {\n\
         req.cms.kv.delete(\"old\").await?;\n\
         }\n\
         json_response(StatusCode::OK, &Document::new().with(\"last\", \
         last.prop(\"names\").defined_or(Value::Null)))"
    );
}

#[test]
fn a_set_can_be_missing() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const around = (groups, first) => {
                const ids = new Set([first])
                for (const { id, parent } of groups) if (ids.has(parent)) ids.add(id)
                return ids
            }
            const rule = async (req) => {
                const { first, groups, items } = await req.json()
                const inside = first != null ? around(groups, first) : null
                return Response.json(items.filter((item) => !inside || inside.has(item.group)))
            }"
        ),
        "fn around(groups: Option<&Value>, first: Option<&Value>) -> Set {\n\
         let mut ids = Set::new(json!([first.cloned()]));\n\
         for item in groups.each().iter() {\n\
         if ids.contains(item.prop(\"parent\")) {\n\
         ids.add(item.prop(\"id\"));\n\
         }\n\
         }\n\
         ids\n\
         }\n\
         let source = read_json(&req).await?;\n\
         let inside = if !source.prop(\"first\").is_nullish() { \
         Some(around(source.prop(\"groups\"), source.prop(\"first\"))) } else { None };\n\
         json_response(StatusCode::OK, &source.prop(\"items\").list().map(|items| \
         items.iter().filter(|item| inside.is_none() || inside.as_ref().is_some_and(|own| \
         own.contains(item.prop(\"group\")))).cloned().collect::<Value>()))"
    );
}

#[test]
fn parts_of_a_query_are_shared() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { sql } from '@payloadcms/db-postgres'
            const NEVER = '9999-12-31'
            const isOneOf = (names) =>
                names.length ? sql`p.\"name\" IN (${sql.join(names.map((name) => sql`${name}`), sql`, `)})` : sql`false`
            const isFixed = isOneOf(['a', 'b'])
            const isOver = sql`p.until < ${sql.raw(`'${NEVER}'`)} AND NOT ${isFixed}`
            const rule = async (req) => {
                await req.payload.db.drizzle.execute(
                    sql`DELETE FROM posts p WHERE ${isOver} OR (${isFixed} AND p.id = ${req.query.id})`,
                )
                return Response.json({})
            }"
        ),
        "fn is_fixed() -> Sql {\n\
         sql(\"p.\\\"name\\\" IN (\", []).then(sql_list(list_of(json!([\"a\", \
         \"b\"])).into_iter().map(|item: Value| sql(\"$1\", [item.to_json()])), &sql(\", \", \
         []))).then(sql(\")\", []))\n\
         }\n\
         fn is_over() -> Sql {\n\
         sql(\"p.until < \", []).then(sql(\"'9999-12-31'\", [])).then(sql(\" AND NOT \", \
         [])).then(is_fixed())\n\
         }\n\
         req.cms.drizzle().execute(sql(\"DELETE FROM posts p WHERE \", \
         []).then(is_over()).then(sql(\" OR (\", [])).then(is_fixed()).then(sql(\" AND p.id = \
         $1)\", [req.query.prop(\"id\").cloned()]))).await?;\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn work_in_the_background_is_given_an_object() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const runLater = (payload, args) => {
                const { key } = args
                void payload.jobs.run({ limit: 1 }).catch((error) => {
                    payload.logger.warn({ error, key }, 'failed')
                })
            }
            const rule = async (req) => {
                runLater(req.payload, { key: 'a', task: 'send' })
                return Response.json({})
            }"
        ),
        "fn run_later(cms: &Cms, args: Option<&Value>) {\n\
         {\n\
         let args = args.cloned();\n\
         let cms = cms.clone();\n\
         in_background(async move {\n\
         if let Err(error) = cms.run(RunJobs::new().limit(1)).await {\n\
         log::warn(format!(\"{} failed\", log::text(Document::new().with(\"error\", \
         error.error_text()).with(\"key\", args.prop(\"key\")))));\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         }\n\
         run_later(&req.cms, Some(&json!({ \"key\": \"a\", \"task\": \"send\" })));\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn numbers_of_items_are_compared() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const idOf = (value) => (value && typeof value === 'object' ? value.id : value)
            const rule = ({ data, originalDoc }) => {
                const items = data.items ?? []
                const kept = items.filter((item) => idOf(item.product) !== originalDoc.id)
                return kept.length !== items.length ? { ...data, items: kept } : data
            }"
        ),
        "fn id_of(value: Option<&Value>) -> Option<Value> {\n\
         if value.is_truthy() && value.type_of() == \"object\" { value.prop(\"id\").cloned() } \
         else { value.cloned() }\n\
         }\n\
         let items = args.data.prop(\"items\").defined_or(json!([]));\n\
         let kept = items.list().map(|items| items.iter().filter(|item| \
         !id_of(item.prop(\"product\")).is(args.original_doc.prop(\"id\"))).cloned().collect::<Value>());\n\
         if !kept.length().is(items.length()) { Some(args.data.with(\"items\", &kept)) } else \
         { Some(args.data) }"
    );
}

#[test]
fn work_in_the_background_ends_with_its_last_steps() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const open = new Set()
            const noteFor = (payload) => (error, title) =>
                payload.logger.warn({ error, title }, 'not done')
            const runOnce = (payload, title) => {
                if (open.has(title)) return
                open.add(title)
                const note = noteFor(payload)
                void payload.jobs
                    .run({ limit: 3 })
                    .catch((error) => note(error, title))
                    .finally(() => open.delete(title))
            }
            const rule = ({ data, req }) => {
                runOnce(req.payload, `${data.kind}/${data.title}`)
                return data
            }"
        ),
        "let mut open = lock_open();\n\
         run(|| {\n\
         let title = format!(\"{}/{}\", args.data.prop(\"kind\").to_text(), \
         args.data.prop(\"title\").to_text());\n\
         if open.contains(&title) {\n\
         return;\n\
         }\n\
         open.add(&title);\n\
         {\n\
         let cms = args.req.cms.clone();\n\
         let title = title.clone();\n\
         in_background(async move {\n\
         if let Err(error) = cms.run(RunJobs::new().limit(3)).await {\n\
         log::warn(format!(\"{} not done\", log::text(Document::new().with(\"error\", \
         error.error_text()).with(\"title\", &title))));\n\
         }\n\
         let mut open = lock_open();\n\
         open.delete(&title);\n\
         Ok(())\n\
         });\n\
         }\n\
         });\n\
         Some(args.data)"
    );
}

#[test]
fn work_in_the_background_calls_functions_around_it() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const log = (payload, parts) => payload.logger.error({ from: 'mail', ...parts }, 'failed')
            const rule = ({ data, req }) => {
                const nameOf = (id) => `post ${id}`
                const send = async (to) => {
                    await req.payload.sendEmail({ subject: data.title, to })
                }
                void send(data.email).catch((error) => log(req.payload, { error, name: nameOf(data.id) }))
                return data
            }"
        ),
        "{\n\
         let data = args.data.clone();\n\
         let req = args.req.clone();\n\
         in_background(async move {\n\
         if let Err(error) = req.cms.send_email(EmailMessage { subject: \
         data.prop(\"title\").string(), \
         ..EmailMessage::default().to(addresses(data.prop(\"email\"))) }).await {\n\
         log::error(format!(\"{} failed\", log::text(Document::new().with(\"from\", \
         \"mail\").with_all(Document::new().with(\"error\", error.error_text()).with(\"name\", \
         format!(\"post {}\", data.prop(\"id\").to_text()))))));\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn only_a_missing_value_gets_the_default() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const day = (from = new Date(0)) => from.toISOString()
            const rule = async ({ data, req }) => {
                const { count = 1, size = await req.payload.kv.get('size') } = data
                const from = data.from ? new Date(data.from) : undefined
                return { ...data, count, day: day(from), size }
            }"
        ),
        "let count = args.data.prop(\"count\").given_or(1);\n\
         let size = match args.data.prop(\"size\").cloned() {\n\
         None => args.req.cms.kv.get(\"size\").await?.defined_or(Value::Null),\n\
         value => value,\n\
         };\n\
         let from = if args.data.prop(\"from\").is_truthy() { \
         Some(time_of(args.data.prop(\"from\"))) } else { None };\n\
         Ok(Some(args.data.with(\"count\", &count).with(\"day\", \
         valid_iso_date(from.unwrap_or_else(|| time_of(0)))?).with(\"size\", &size)))"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const day = (from = new Date(0)) => from?.toISOString()
            const rule = async ({ data }) => {
                const from = data.from === 1 ? null : data.from ? new Date(data.from) : undefined
                return { ...data, day: day(from) }
            }"
        ),
        "calls `day`, which gives a default to a value that can also be `null`"
    );
}

#[test]
fn defaults_are_taken_once_and_at_their_place() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const check = async (count) => {
                if (count > 2) throw new Error('Too many')
                return count
            }
            const rule = async ({ data, req }) => {
                const { list = await req.payload.kv.get('list'), count = data.items.length } = data
                const { most = await check(count) } = data
                await req.payload.kv.set('list', 1)
                data.items.push(count)
                return { count, items: data.items, list, most, twice: [list, list] }
            }"
        ),
        "fn check(count: Option<&Value>) -> Result<Option<Value>> {\n\
         if count.to_number() > 2.0 {\n\
         return Err(Error::internal(\"Too many\").with_name(\"Error\"));\n\
         }\n\
         Ok(count.cloned())\n\
         }\n\
         let list = match args.data.prop(\"list\").cloned() {\n\
         None => args.req.cms.kv.get(\"list\").await?.defined_or(Value::Null),\n\
         value => value,\n\
         };\n\
         let count = args.data.prop(\"count\").given_or(args.data.prop(\"items\").length());\n\
         let most = match args.data.prop(\"most\").cloned() {\n\
         None => check(count.as_ref())?,\n\
         value => value,\n\
         };\n\
         args.req.cms.kv.set(\"list\", json!(1)).await?;\n\
         args.data.append_at(&[\"items\"], &count);\n\
         Ok(Some(Document::new().with(\"count\", &count).with(\"items\", \
         args.data.prop(\"items\")).with(\"list\", &list).with(\"most\", \
         &most).with(\"twice\", json!([list.clone(), list.clone()]))))"
    );
}

#[test]
fn work_later_reads_the_right_object() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = async ({ data, req }) => {
                const { from, to } = (await req.payload.kv.get('move')) ?? {}
                const move = async () => {
                    const { count = 0 } = (await req.payload.kv.get(from)) ?? {}
                    await req.payload.kv.set(to, { count })
                }
                setTimeout(() => void move(), 5)
                return data
            }"
        ),
        "let source = \
         args.req.cms.kv.get(\"move\").await?.defined_or(Value::Null).defined_or(json!({}));\n\
         {\n\
         let req = args.req.clone();\n\
         let source = source.cloned();\n\
         in_background(async move {\n\
         let source = source.as_ref();\n\
         sleep(5).await;\n\
         {\n\
         let req = req.clone();\n\
         let source = source.clone();\n\
         in_background(async move {\n\
         {\n\
         let source_2 = \
         req.cms.kv.get(&source.prop(\"from\").to_text()).await?.defined_or(Value::Null).defined_or(json!({}));\n\
         let count = source_2.prop(\"count\").given_or(0);\n\
         req.cms.kv.set(&source.prop(\"to\").to_text(), \
         Value::from(Document::new().with(\"count\", &count))).await?;\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn results_are_given_as_they_were() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const seen = new Map()
                const grow = (count) => {
                    data.items.push({ count })
                    return count
                }
                const mark = (size, key) => {
                    seen.set(key, true)
                    return size
                }
                const move = (keys) => {
                    data.address.city = 'Bern'
                    return keys
                }
                return {
                    count: grow(data.items.length),
                    keys: move(Object.keys(data.address)),
                    path: ((url) => { data.link = 'x'; return url.pathname })(new URL(data.link)),
                    size: mark(seen.size, 'a'),
                }
            }"
        ),
        "let mut seen = Map::default();\n\
         Ok(Some(Document::new().with(\"count\", run(|| {\n\
         let count = args.data.prop(\"items\").length();\n\
         args.data.append_at(&[\"items\"], Document::new().with(\"count\", count));\n\
         count.to_json()\n\
         })).with(\"keys\", run(|| {\n\
         let keys = keys(args.data.prop(\"address\"));\n\
         args.data.assign_at(&[\"address\", \"city\"], \"Bern\");\n\
         keys.to_json()\n\
         })).with(\"path\", run(|| -> Result<_> {\n\
         let url = Url::new(args.data.prop(\"link\"))?;\n\
         args.data.assign(\"link\", \"x\");\n\
         Ok(Some(Value::from(url.pathname())))\n\
         })?).with(\"size\", run(|| {\n\
         let size = seen.len();\n\
         seen.set(\"a\", true);\n\
         Some(Value::from(size))\n\
         }))))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const { length } = data.items
                data.items.push(length)
                return { length }
            }"
        ),
        "let length = args.data.prop(\"items\").length();\n\
         args.data.append_at(&[\"items\"], length);\n\
         Some(Document::new().with(\"length\", length))"
    );
}

#[test]
fn a_default_calls_a_function_of_the_file() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const names = (list) => {
                const all = []
                for (const { name } of list) all.push(name)
                return all.join('-')
            }
            const rule = ({ data }) => {
                const titleOf = ({ title = names(data.items) }) => title
                return { title: titleOf(data) }
            }"
        ),
        "fn names(list: Option<&Value>) -> Option<Value> {\n\
         let mut all: Option<Value> = Some(json!([]));\n\
         for item in list.each().iter() {\n\
         all.append(item.prop(\"name\"));\n\
         }\n\
         all.join(\"-\").to_json()\n\
         }\n\
         Some(Document::new().with(\"title\", \
         args.data.prop(\"title\").given_or(names(args.data.prop(\"items\")))))"
    );
}

#[test]
fn values_from_before_a_change_are_kept() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const { price: old, name } = data.items[0]
                const [first, second] = data.lines
                data.items[0].price = 5
                data.lines[0] = second
                data.lines[1] = first
                data.name = name
                return { ...data, old }
            }"
        ),
        "let source = args.data.prop(\"items\").prop(0).cloned();\n\
         let source_2 = args.data.prop(\"lines\").cloned();\n\
         let first = source_2.prop(0).cloned();\n\
         args.data.assign_at(&[\"items\", \"0\", \"price\"], 5);\n\
         args.data.assign_at(&[\"lines\", \"0\"], source_2.prop(1));\n\
         args.data.assign_at(&[\"lines\", \"1\"], &first);\n\
         args.data.assign(\"name\", source.prop(\"name\"));\n\
         Some(args.data.with(\"old\", source.prop(\"price\")))"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const { lines } = data
                if (data.name) data.lines = []
                lines.push('x')
                return { ...data, own: lines }
            }"
        ),
        "changes a value that is also kept elsewhere"
    );
}

#[test]
fn the_right_side_runs_only_when_it_is_needed() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "let count = 0
            const next = () => {
                count += 1
                return count
            }
            const rule = ({ data }) => {
                let own = 0
                const step = () => {
                    own += 1
                    return own
                }
                const all = { a: data.a && step(), b: data.b || step(), c: data.c ?? next() }
                return { ...all, d: data.d ?? data.items.pop(), own }
            }"
        ),
        "fn next(count: &mut Option<Value>) -> Option<Value> {\n\
         *count = Some(add(&*count, 1));\n\
         count.clone()\n\
         }\n\
         let mut own: Option<Value> = Some(json!(0));\n\
         let mut count = lock_count();\n\
         let all = Document::new().with(\"a\", match args.data.prop(\"a\").cloned() {\n\
         value if value.is_truthy() => run(|| {\n\
         own = Some(add(&own, 1));\n\
         own.clone()\n\
         }),\n\
         value => value,\n\
         }).with(\"b\", match args.data.prop(\"b\").cloned() {\n\
         value if value.is_truthy() => value,\n\
         _ => run(|| {\n\
         own = Some(add(&own, 1));\n\
         own.clone()\n\
         }),\n\
         }).with(\"c\", match args.data.prop(\"c\").cloned() {\n\
         value if !value.is_nullish() => value,\n\
         _ => next(&mut count),\n\
         });\n\
         Some(all.with(\"d\", match args.data.prop(\"d\").cloned() {\n\
         value if !value.is_nullish() => value,\n\
         _ => args.data.take_last_at(&[\"items\"]),\n\
         }).with(\"own\", &own))"
    );
}

#[test]
fn a_map_or_set_only_changes_its_own_entry_in_a_loop() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const cache = new Map()
            const rule = ({ data }) => {
                for (const [key, value] of cache) {
                    if (value < data.count) cache.delete(key)
                }
                for (const key of cache.keys()) cache.set(key, 0)
                return data
            }"
        ),
        "let mut cache = lock_cache();\n\
         for item in cache.entries().each().iter() {\n\
         if item.prop(1).is_below(args.data.prop(\"count\")) {\n\
         cache.delete(item.prop(0));\n\
         }\n\
         }\n\
         for key in cache.keys().each().iter() {\n\
         cache.set(key, 0);\n\
         }\n\
         Some(args.data)"
    );
    for lines in [
        "const all = new Set(data.tags); for (const tag of all) { if (tag > 2) all.add(tag - 1) }",
        "const all = new Map(); for (const [key, value] of all) { if (!value) all.clear() }",
        "const all = new Map(); all.forEach((value, key) => { all.set(`${key}2`, value) })",
    ] {
        let code = format!("const rule = ({{ data }}) => {{ {lines}; return data }}");
        assert_eq!(
            reason(&BEFORE_CHANGE, &code),
            "changes a list while it loops over it"
        );
    }
}

#[test]
fn a_number_that_is_kept_can_be_nan() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const minutesOf = (time) => {
                const [hour, minute = 0] = time.split(':').map(Number)
                return isNaN(hour) ? null : hour * 60 + minute
            }
            const rule = ({ data }) => {
                data.minutes = minutesOf(data.time)
                data.sizes = data.sizes.map((size) => parseInt(size)).filter(Number.isFinite)
                data.size = data.sizes[0] + data.other
                return data
            }"
        ),
        "fn minutes_of(time: Option<&Value>) -> Option<Value> {\n\
         let source = time.split(\":\").list().map(|items| items.iter().map(|item| \
         item.to_number().to_json()).collect::<Value>());\n\
         let minute = source.prop(1).given_or(0);\n\
         if source.prop(0).kept_number().to_number().is_nan() { Some(Value::Null) } else { \
         Some(add(source.prop(0).kept_number().to_number() * 60.0, minute.kept_number())) }\n\
         }\n\
         let value = minutes_of(args.data.prop(\"time\"));\n\
         args.data.assign(\"minutes\", value);\n\
         let value = args.data.prop(\"sizes\").list().map(|items| items.iter().map(|size| \
         parse_int(size, 0).to_json()).collect::<Value>()).list().map(|items| \
         items.iter().filter(|item| \
         item.kept_number().is_number()).cloned().collect::<Value>());\n\
         args.data.assign(\"sizes\", value);\n\
         let value = add(args.data.prop(\"sizes\").prop(0).kept_number(), \
         args.data.prop(\"other\"));\n\
         args.data.assign(\"size\", value);\n\
         Some(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                let lowest = Infinity
                let total = 0
                for (const { price } of data.items) {
                    if (price < lowest) lowest = price
                    total += Number(price)
                }
                return { lowest: lowest === Infinity ? null : lowest, isBad: isNaN(total) }
            }"
        ),
        "let mut lowest: Option<Value> = None;\n\
         let mut total: Option<Value> = Some(json!(0));\n\
         for item in args.data.prop(\"items\").each().iter() {\n\
         if item.prop(\"price\").is_below(lowest.missing_as(f64::INFINITY)) {\n\
         lowest = item.prop(\"price\").cloned();\n\
         }\n\
         total = Some(add(total.kept_number(), item.prop(\"price\").to_number()));\n\
         }\n\
         Some(Document::new().with(\"lowest\", if \
         lowest.missing_as(f64::INFINITY).is(f64::INFINITY) { Some(Value::Null) } else { \
         lowest.missing_as(f64::INFINITY).to_json() }).with(\"isBad\", \
         total.kept_number().to_number().is_nan()))"
    );
    for (lines, expected) in [
        (
            "const size = data.name ? Number(data.name) : null; data.isBad = isNaN(size)",
            "tests a value that can be `NaN` or `null`",
        ),
        (
            "data.isBad = data.names.map(Number).includes(NaN)",
            "looks for `NaN`",
        ),
        (
            "const range = { low: Infinity }; data.isLow = data.size < range.low",
            "uses `Infinity` as a value",
        ),
    ] {
        let code = format!("const rule = ({{ data }}) => {{ {lines}; return data }}");
        assert_eq!(reason(&BEFORE_CHANGE, &code), expected);
    }
}

#[test]
fn an_object_is_not_shared_with_a_later_change() {
    for lines in [
        "const drop = (list) => list.pop(); return { items: data.items, last: drop(data.items) }",
        "const state = { step: 0 }; const next = () => { state.step += 1; return state }
         const first = next(); next(); return { first, state }",
    ] {
        let code = format!("const rule = ({{ data }}) => {{ {lines} }}");
        assert_eq!(
            reason(&BEFORE_CHANGE, &code),
            "changes a value that is also kept elsewhere"
        );
    }
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const state = { step: 0 }
                const next = () => { state.step += 1; return state }
                return { items: data.items.length, last: data.items.pop(), step: next().step }
            }"
        ),
        "let mut state = document! { \"step\": 0 };\n\
         Some(Document::new().with(\"items\", \
         args.data.prop(\"items\").length()).with(\"last\", \
         args.data.take_last_at(&[\"items\"])).with(\"step\", run(|| {\n\
         let value = add(state.prop(\"step\"), 1);\n\
         state.assign(\"step\", value);\n\
         state.to_json()\n\
         }).prop(\"step\")))"
    );
}

#[test]
fn a_missing_item_is_not_null() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const isDefined = (own) => own !== undefined
            const rule = ({ data }) => {
                data.names = [data.name, data.other].filter((own) => own !== undefined)
                data.notes = data.items.map((item) => item.note).filter(isDefined)
                data.sizes = data.items.map((item) => {
                    if (item.size > 1) return item.size
                }).filter((own) => typeof own !== 'undefined')
                data.byName = Object.fromEntries(data.items.map((item) => [item.name, item.note]))
                return data
            }"
        ),
        "let value = [args.data.prop(\"name\").cloned(), \
         args.data.prop(\"other\").cloned()].into_iter().flatten().collect::<Value>();\n\
         args.data.assign(\"names\", value);\n\
         let value = args.data.prop(\"items\").list().map(|items| \
         items.iter().filter_map(|item| item.prop(\"note\").cloned()).collect::<Value>());\n\
         args.data.assign(\"notes\", value);\n\
         let value = {\n\
         let mut items = Vec::new();\n\
         for item in args.data.prop(\"items\").list().into_iter().flatten() {\n\
         if item.prop(\"size\").to_number() > 1.0 {\n\
         items.extend(item.prop(\"size\").cloned());\n\
         continue;\n\
         }\n\
         \n\
         }\n\
         Value::Array(items)\n\
         };\n\
         args.data.assign(\"sizes\", value);\n\
         let value = \
         Some(Value::from(from_entries(args.data.prop(\"items\").list().map(|items| \
         items.iter().map(|item_2| Some(pair(item_2.prop(\"name\"), \
         item_2.prop(\"note\")))).collect::<Value>()))));\n\
         args.data.assign(\"byName\", value);\n\
         Some(args.data)"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const changes = { name: data.other, size: 1 }
                const [first = 'none', , third] = [data.name, 'b', data.size]
                return { ...data, ...changes, first, third }
            }"
        ),
        "let changes = Document::new().with(\"name\", \
         args.data.prop(\"other\")).with(\"size\", 1);\n\
         let first = args.data.prop(\"name\").given_or(\"none\");\n\
         Some(args.data.clone().with_all_of(&changes, &[\"name\"]).with(\"first\", \
         &first).with(\"third\", args.data.prop(\"size\")))"
    );
    for lines in [
        "const all = [data.name, data.other]; data.isMissing = all[1] === undefined",
        "const all = data.items.map((item) => item.note); data.notes = all.filter((own) => own !== null)",
        "const all = [data.name, data.other]; const [name, other = 'none'] = all; data.name = other",
        "data.kinds = [data.name, data.other].map((own) => typeof own)",
        "data.isMissing = [data.name, data.other].includes(undefined)",
    ] {
        let code = format!("const rule = ({{ data }}) => {{ {lines}; return data }}");
        assert_eq!(
            reason(&BEFORE_CHANGE, &code),
            "tells `undefined` from `null` in a list"
        );
    }
}

#[test]
fn a_copied_request_can_be_without_headers() {
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const sourceOf = (req: PayloadRequest) => {
                const headers = (req as { headers?: unknown }).headers
                if (!headers || typeof (headers as Headers).get !== 'function') return 'system'
                return headers.get('x-from') ?? 'api'
            }
            const rule = async ({ req, value }) => {
                const signedIn = { ...req, user: value } as PayloadRequest
                await req.payload.create({ collection: 'logs', data: { source: sourceOf(signedIn) }, req })
                return value
            }"
        ),
        "fn source_of(req: &Req) -> Option<Value> {\n\
         if !has_headers(req) {\n\
         return Some(Value::from(\"system\"));\n\
         }\n\
         req.headers.header(\"x-from\").defined_or(\"api\")\n\
         }\n\
         let signed_in = request_copy(&args.req).with(|parts| {\n\
         parts.user = user_of(&args.value);\n\
         });\n\
         args.req.cms.create(Create::new(\"logs\", Document::new().with(\"source\", \
         source_of(&signed_in))).req(&args.req)).await?;\n\
         Ok(args.value)"
    );
    assert_eq!(
        body(
            &FIELD_HOOK,
            "const rule = async ({ req }) => {
                const own = { ...req, user: null }
                const same = (req) => typeof req.headers?.get === 'function' && req.headers !== undefined
                return { a: !!req.headers, b: same(own), c: same(req), d: own.headers && own.headers.get('a'), e: own.method === 'POST' }
            }"
        ),
        "let own = request_copy(&args.req).with(|parts| {\n\
         parts.user = None;\n\
         });\n\
         Some(Value::from(Document::new().with(\"a\", true).with(\"b\", has_headers(&own) && \
         has_headers(&own)).with(\"c\", true).with(\"d\", if has_headers(&own) { \
         own.headers.header(\"a\").to_json() } else { None }).with(\"e\", \
         method_of(&own).is(\"POST\"))))"
    );
}

#[test]
fn work_nobody_waits_for_takes_the_values_of_its_helper() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const clean = async (payload: BasePayload, args: { by: string }) => {
                const { by } = args
                void payload.kv.delete('unused').catch((error: unknown) => {
                    payload.logger.warn({ by, error }, 'could not clean')
                })
            }
            const rule = async (req) => {
                await clean(req.payload, { by: `look:${req.user?.id}` })
                return Response.json({})
            }"
        ),
        "fn clean(cms: &Cms, args: Option<&Value>) {\n\
         {\n\
         let args = args.cloned();\n\
         let cms = cms.clone();\n\
         in_background(async move {\n\
         if let Err(error) = cms.kv.delete(\"unused\").await {\n\
         log::warn(format!(\"{} could not clean\", log::text(Document::new().with(\"by\", \
         args.prop(\"by\")).with(\"error\", error.error_text()))));\n\
         }\n\
         Ok(())\n\
         });\n\
         }\n\
         }\n\
         clean(&req.cms, Some(&Value::from(Document::new().with(\"by\", format!(\"look:{}\", \
         req.user.prop(\"id\").to_text())))));\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn a_rule_can_give_all_its_arguments_to_other_rules() {
    assert_eq!(
        body(
            &ACCESS,
            "const isAdmin = ({ req: { user } }) => Boolean(user && user.rank === 'admin')
            const mayUse = (name: string) => ({ req: { user } }) => Boolean(user?.rights?.includes(name))
            const canEdit = (args) => isAdmin(args) || mayUse('pages')(args)
            const rule = async ({ req, slug }) => (await canEdit({ req, slug })) === true"
        ),
        "(args.req.user.is_some() && args.req.user.prop(\"rank\").is(\"admin\") || \
         args.req.user.prop(\"rights\").includes(\"pages\"))"
    );
}

#[test]
fn a_part_of_an_object_is_followed_by_its_own_name() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const result: { errors: string[]; link?: string } = { errors: [] }
                const { errors } = result
                if (typeof data.link === 'string') result.link = data.link.trim()
                else errors.push('Not a text')
                data.result = result
                return data
            }"
        ),
        "let mut result = document! { \"errors\": [] };\n\
         if args.data.prop(\"link\").type_of() == \"string\" {\n\
         result.assign(\"link\", args.data.prop(\"link\").trimmed());\n\
         } else {\n\
         result.append_at(&[\"errors\"], \"Not a text\");\n\
         }\n\
         args.data.assign(\"result\", &result);\n\
         Some(args.data)"
    );
    assert_eq!(
        reason(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const own: { errors: string[]; last?: string[] } = { errors: [] }
                const errors = own.errors
                own.last = errors
                errors.push('x')
                data.own = own
                return data
            }"
        ),
        "changes a value after it was stored"
    );
}

#[test]
fn a_loop_goes_on_from_inside_of_a_try() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = async ({ data, req }) => {
                for (const item of data.items) {
                    try {
                        if (!item.term) continue
                        await req.payload.delete({ collection: 'terms', id: item.id, req })
                        data.count++
                    } catch (error) {
                        req.payload.logger.error({ error }, 'failed')
                    }
                }
                return data
            }"
        ),
        "for item in args.data.prop(\"items\").each().into_owned() {\n\
         if let Err(error) = run_async(async {\n\
         if !item.prop(\"term\").is_truthy() {\n\
         return Ok(());\n\
         }\n\
         args.req.cms.delete_by_id(DeleteById::new(\"terms\", \
         item.prop(\"id\").to_id()).req(&args.req)).await?;\n\
         let value = add(args.data.prop(\"count\"), 1);\n\
         args.data.assign(\"count\", value);\n\
         Ok(())\n\
         }).await {\n\
         log::error(format!(\"{} failed\", log::text(Document::new().with(\"error\", \
         error.error_text()))));\n\
         }\n\
         }\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn a_stored_object_can_be_kept_next_to_the_object_it_goes_into() {
    assert_eq!(
        body(
            &TASK,
            "const rule = async ({ req }) => {
                const seen = (await req.payload.kv.get<Record<string, string>>('seen')) ?? {}
                const own = { least: 1, seen }
                const { docs } = await req.payload.find({ collection: 'goods', req })
                for (const { id } of docs) {
                    if (own.seen[id]) continue
                    seen[id] = 'new'
                }
                await req.payload.kv.set('seen', seen)
                return { output: {} }
            }"
        ),
        "let seen: Option<Value> = \
         args.req.cms.kv.get(\"seen\").await?.defined_or(Value::Null).defined_or(json!({}));\n\
         let mut own = Document::new().with(\"least\", 1).with(\"seen\", &seen);\n\
         let source = args.req.cms.find(Find::new(\"goods\").req(&args.req)).await?;\n\
         for item in &source.docs {\n\
         if own.prop(\"seen\").prop(&item.prop(\"id\").to_text()).is_truthy() {\n\
         continue;\n\
         }\n\
         own.assign_at(&[\"seen\", &item.prop(\"id\").to_text()], \"new\");\n\
         }\n\
         args.req.cms.kv.set(\"seen\", \
         own.prop(\"seen\").cloned().unwrap_or_default()).await?;\n\
         Ok(Document::new())"
    );
}

#[test]
fn work_inside_of_a_finished_promise_is_done() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const check = (name: string) => {
                if (name === 'x') throw new Error('No')
                return name
            }
            const rule = async ({ data }) => {
                await Promise.resolve(check(data.name))
                return data
            }"
        ),
        "fn check(name: Option<&Value>) -> Result<Option<Value>> {\n\
         if name.is(\"x\") {\n\
         return Err(Error::internal(\"No\").with_name(\"Error\"));\n\
         }\n\
         Ok(name.cloned())\n\
         }\n\
         check(args.data.prop(\"name\"))?;\n\
         Ok(Some(args.data))"
    );
}

#[test]
fn a_format_is_kept_in_a_map() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const formats = new Map<string, Intl.DateTimeFormat>()
            const formatFor = (timeZone: string) => {
                let format = formats.get(timeZone)
                if (!format) {
                    format = new Intl.DateTimeFormat('en-CA', { timeZone, year: 'numeric' })
                    formats.set(timeZone, format)
                }
                return format
            }
            const rule = ({ data }) => {
                const parts = formatFor(data.zone).formatToParts(new Date(data.at))
                return { year: parts.find((part) => part.type === 'year')?.value ?? '' }
            }"
        ),
        "fn format_for(formats: &mut Map, time_zone: Option<&Value>) -> Result<Option<Value>> \
         {\n\
         let mut format: Option<Value> = formats.get(time_zone).cloned();\n\
         if !format.is_truthy() {\n\
         format = \
         Some(DateFormat::new(\"en-CA\").try_time_zone(time_zone)?.year(\"numeric\").kept());\n\
         formats.set(time_zone, &format);\n\
         }\n\
         Ok(format)\n\
         }\n\
         let mut formats = lock_formats();\n\
         let parts = KeptFormat::of(format_for(&mut formats, \
         args.data.prop(\"zone\"))?)?.format_to_parts(time_of(args.data.prop(\"at\")))?;\n\
         Ok(Some(Document::new().with(\"year\", parts.list().and_then(|items| \
         items.iter().find(|part| \
         part.prop(\"type\").is(\"year\"))).prop(\"value\").defined_or(\"\"))))"
    );
}

#[test]
fn sets_are_kept_in_a_map() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
                const groups = new Map<string, Set<string>>()
                for (const { kind, name } of data.items) {
                    const names = groups.get(kind) ?? new Set<string>()
                    names.add(name)
                    groups.set(kind, names)
                }
                groups.get('a')?.delete('x')
                return {
                    all: [...groups].map(([kind, names]) => ({ kind, names: [...names] })),
                    isKnown: groups.get('a')?.has('y'),
                }
            }"
        ),
        "let mut groups = Map::default();\n\
         for item in args.data.prop(\"items\").each().iter() {\n\
         let mut names: Option<Value> = \
         groups.get(item.prop(\"kind\")).defined_or(Set::default().kept());\n\
         names.add_item(item.prop(\"name\"));\n\
         groups.set(item.prop(\"kind\"), &names);\n\
         }\n\
         groups.get_mut(\"a\").delete_item(\"x\");\n\
         Some(Document::new().with(\"all\", groups.entries().list().map(|items| \
         items.iter().map(|item_2| Some(Value::from(Document::new().with(\"kind\", \
         item_2.prop(0)).with(\"names\", \
         join_lists([item_2.prop(1).cloned()]))))).collect::<Value>())).with(\"isKnown\", \
         groups.get(\"a\").if_present(|value| value.has_item(\"y\"))))"
    );
}

#[test]
fn a_function_returns_several_values() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { sql } from '@payloadcms/db-postgres'
            const filtersOf = (query) => {
                const where = [sql`a = 1`]
                const having = [sql`count(*) > 0`]
                if (query.name) where.push(sql`name = ${query.name}`)
                return { having: sql.join(having, sql` AND `), where: sql.join(where, sql` AND `) }
            }
            const rule = async (req) => {
                const { having, where } = filtersOf(req.query)
                const { rows } = await req.payload.db.drizzle.execute(
                    sql`SELECT a FROM b WHERE ${where} GROUP BY a HAVING ${having}`,
                )
                return Response.json(rows)
            }"
        ),
        "fn filters_of(query: Option<&Value>) -> (Sql, Sql) {\n\
         let mut where_: Vec<Sql> = vec![sql(\"a = 1\", [])];\n\
         let having: Vec<Sql> = vec![sql(\"count(*) > 0\", [])];\n\
         if query.prop(\"name\").is_truthy() {\n\
         where_.push(sql(\"name = $1\", [query.prop(\"name\").cloned()]));\n\
         }\n\
         (sql_list(having.clone(), &sql(\" AND \", [])), sql_list(where_.clone(), &sql(\" AND \
         \", [])))\n\
         }\n\
         let parts = filters_of(req.query.to_json().as_ref());\n\
         let having = parts.0;\n\
         let where_ = parts.1;\n\
         let source = req.cms.drizzle().execute(sql(\"SELECT a FROM b WHERE \", \
         []).then(where_.clone()).then(sql(\" GROUP BY a HAVING \", \
         [])).then(having.clone())).await?;\n\
         json_response(StatusCode::OK, &source.prop(\"rows\"))"
    );
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const perhaps = (items, isOn) => {
                if (!isOn) return { count: 0, prices: null }
                const prices = new Map(items.map(({ name, price }) => [name, price]))
                return { count: prices.size, prices }
            }
            const rule = ({ data }) => {
                const found = perhaps(data.items, data.isOn)
                return { count: found.count, first: found.prices?.get('a'), has: found.prices?.has('a') ?? 'no' }
            }"
        ),
        "fn perhaps(items: Option<&Value>, is_on: Option<&Value>) -> (Option<Value>, \
         Option<Map>) {\n\
         if !is_on.is_truthy() {\n\
         return (Some(json!(0)), None);\n\
         }\n\
         let prices = Map::new(items.list().map(|items| items.iter().map(|item| \
         Some(pair(item.prop(\"name\"), item.prop(\"price\")))).collect::<Value>()));\n\
         (Some(Value::from(prices.len())), Some(prices.clone()))\n\
         }\n\
         let found = perhaps(args.data.prop(\"items\"), args.data.prop(\"isOn\"));\n\
         let found_count = found.0;\n\
         let found_prices = found.1;\n\
         Some(Document::new().with(\"count\", &found_count).with(\"first\", \
         found_prices.as_ref().and_then(|own| own.get(\"a\"))).with(\"has\", \
         (found_prices.as_ref().map(|own| own.contains(\"a\"))).defined_or(\"no\")))"
    );
}

#[test]
fn an_object_can_stand_at_two_places_of_one_value() {
    for lines in [
        "const own = { count: 0 }; const list = [own]; list.push(own); list[0].count = 3; \
         return { list }",
        "const own = { count: 0 }; const list = []; for (const item of data.items) list.push(own); \
         list[0].count = 3; return { list }",
        "const own = []; const all = new Map([['x', own], ['y', own]]); all.get('x').push('a'); \
         return { other: all.get('y') }",
        "const own = { count: 0 }; const found = { first: own, last: own }; found.first.count = 1; \
         return found",
        "const build = (items) => { const found = { all: [], main: [] }; \
         for (const item of items) { const own = { count: 0 }; found.all.push(own); \
         if (item.isMain) found.main.push(own) } return found }; \
         const found = build(data.items); for (const own of found.all) own.count = 2; return found",
    ] {
        let code = format!("const rule = ({{ data }}) => {{ {lines} }}");
        assert_eq!(
            reason(&BEFORE_CHANGE, &code),
            "changes a value that is also kept elsewhere"
        );
    }
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => {
        const own = { count: 0 }
        const list = []
        if (data.name) list.push(own)
        else list.push(own)
        list[0].count = 3
        return { list }
    }"
        ),
        "let mut list: Option<Value> = Some(json!([]));\n\
         if args.data.prop(\"name\").is_truthy() {\n\
         list.append(json!({ \"count\": 0 }));\n\
         } else {\n\
         list.append(json!({ \"count\": 0 }));\n\
         }\n\
         list.assign_at(&[\"0\", \"count\"], 3);\n\
         Some(Document::new().with(\"list\", &list))"
    );
}

#[test]
fn a_test_of_a_missing_list_is_no_boolean() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const has = (list, own) => list?.includes(own)
        const rule = ({ data }) => {
            if (has(data.tags, 'a') || data.names?.includes('b')) return { isOn: true }
            return {
                either: data.tags?.includes('a') || data.names?.includes('b'),
                not: !data.tags?.includes('a') && data.names,
                own: has(data.tags, 'a'),
            }
        }"
        ),
        "if args.data.prop(\"tags\").includes(\"a\") || \
         args.data.prop(\"names\").includes(\"b\") {\n\
         return Some(document! { \"isOn\": true });\n\
         }\n\
         Some(Document::new().with(\"either\", args.data.prop(\"tags\").if_present(|value| \
         value.includes(\"a\")).truthy_or(args.data.prop(\"names\").if_present(|value| \
         value.includes(\"b\")))).with(\"not\", \
         (!args.data.prop(\"tags\").includes(\"a\")).truthy_and(args.data.prop(\"names\"))).with(\"own\", \
         args.data.prop(\"tags\").if_present(|value| value.includes(\"a\"))))"
    );
}

#[test]
fn parts_of_a_result_can_share_objects() {
    for lines in [
        "for (const own of list) own.count = 1; return { main }",
        "main.forEach((own) => { own.count = 1 }); return { list }",
        "list[0].count = 1; return { names: [...byName.values()] }",
    ] {
        let code = format!(
            "const build = (items) => {{
                const list = items.map((item) => ({{ ...item, count: 0 }}))
                const byName = new Map(list.map((item) => [item.name, item]))
                return {{ byName, list, main: list.filter((item) => item.isMain) }}
            }}
            const rule = ({{ data }}) => {{
                const {{ byName, list, main }} = build(data.items)
                {lines}
            }}"
        );
        assert_eq!(
            reason(&BEFORE_CHANGE, &code),
            "changes a value that is also kept elsewhere"
        );
    }
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const build = (items) => {
                const list = items.map((item) => ({ ...item, count: 0 }))
                const names = items.map((item) => ({ name: item.name }))
                return { list, names }
            }
            const rule = ({ data }) => {
                const { list, names } = build(data.items)
                for (const own of list) own.count = 1
                return { list, names }
            }"
        ),
        "fn build(items: Option<&Value>) -> Option<Value> {\n\
         let list = items.list().map(|items| items.iter().map(|item| \
         Some(Value::from(Document::new().with_all(item).with(\"count\", \
         0)))).collect::<Value>());\n\
         let names = items.list().map(|items| items.iter().map(|item| \
         Some(Value::from(Document::new().with(\"name\", \
         item.prop(\"name\"))))).collect::<Value>());\n\
         Some(Value::from(Document::new().with(\"list\", &list).with(\"names\", &names)))\n\
         }\n\
         let source = build(args.data.prop(\"items\"));\n\
         let mut list: Option<Value> = source.prop(\"list\").cloned();\n\
         for own in objects_mut(list.as_mut()) {\n\
         own.assign(\"count\", 1);\n\
         }\n\
         Some(Document::new().with(\"list\", &list).with(\"names\", source.prop(\"names\")))"
    );
}

#[test]
fn a_question_about_a_missing_value_has_no_answer() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const rule = ({ data }) => ({
                has: data.tags?.includes('x'),
                is: data.name?.startsWith('x') ?? 'unknown',
                isNo: data.name?.startsWith('x') === false,
                none: !data.tags?.some((own) => own === 'x'),
            })"
        ),
        "Some(Document::new().with(\"has\", args.data.prop(\"tags\").if_present(|value| \
         value.includes(\"x\"))).with(\"is\", args.data.prop(\"name\").if_present(|value| \
         value.starts_with(\"x\")).defined_or(\"unknown\")).with(\"isNo\", \
         args.data.prop(\"name\").if_present(|value| \
         value.starts_with(\"x\")).is(false)).with(\"none\", \
         !args.data.prop(\"tags\").list().is_some_and(|items| items.iter().any(|own| \
         own.is(\"x\")))))"
    );
}

#[test]
fn options_are_chosen_before_a_search() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const titlesOf = async (payload, as, title) => {
                const access = as === 'all' ? { overrideAccess: true } : { overrideAccess: false, user: as.user }
                const where = title ? { title: { equals: title } } : {}
                const { docs } = await payload.find({ collection: 'posts', where, ...access })
                return docs.map((own) => own.title)
            }
            const rule = async (req) =>
                Response.json({
                    all: await titlesOf(req.payload, 'all'),
                    own: await titlesOf(req.payload, { user: req.user }, req.query.title),
                })"
        ),
        "async fn titles_of(cms: &Cms, as_: Option<&Value>, title: Option<&Value>) -> \
         Result<Option<Value>> {\n\
         let is_first = as_.is(\"all\");\n\
         let access_override_access = is_first;\n\
         let access_user = if is_first { None } else { as_.prop(\"user\").cloned() };\n\
         let where_ = if title.is_truthy() { Some(Value::from(Document::new().with(\"title\", \
         Document::new().with(\"equals\", title.or_null())))) } else { Some(json!({})) };\n\
         let source = \
         cms.find(Find::new(\"posts\").filter(Where::from(where_.to_object())).override_access(access_override_access).user(user_of(&access_user))).await?;\n\
         Ok(Some(source.docs.iter().map(|own| \
         own.prop(\"title\").cloned()).collect::<Value>()))\n\
         }\n\
         json_response(StatusCode::OK, &Document::new().with(\"all\", titles_of(&req.cms, \
         Some(&Value::from(\"all\")), None).await?).with(\"own\", titles_of(&req.cms, \
         Some(&Value::from(Document::new().with(\"user\", &req.user))), \
         req.query.prop(\"title\")).await?))"
    );
}

#[test]
fn settings_and_permissions_are_read() {
    assert_eq!(
        body(
            &ENDPOINT,
            "import { getAccessResults } from 'payload'
            const rule = async (req) => {
                const { config } = req.payload
                const localization = config.localization || null
                const codes = localization ? localization.localeCodes : []
                const blocks = (config.blocks ?? []).map((block) => block.slug)
                const { canAccessAdmin, collections } = await getAccessResults({ req })
                return Response.json({ blocks, canAccessAdmin, codes, posts: collections?.posts })
            }"
        ),
        "let localization = listed_localization(&req.cms.config).truthy_or(Value::Null);\n\
         let codes = if localization.is_truthy() { localization.prop(\"localeCodes\").cloned() \
         } else { Some(json!([])) };\n\
         let blocks = listed_blocks(&req.cms.config).defined_or(json!([])).list().map(|items| \
         items.iter().map(|block| block.prop(\"slug\").cloned()).collect::<Value>());\n\
         let source = access_results(&req).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"blocks\", \
         &blocks).with(\"canAccessAdmin\", source.prop(\"canAccessAdmin\")).with(\"codes\", \
         &codes).with(\"posts\", source.prop(\"collections\").prop(\"posts\")))"
    );
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const { permissions } = await req.payload.auth({ headers: req.headers })
                return Response.json({ isAdmin: permissions.canAccessAdmin })
            }"
        ),
        "let source = req.cms.auth(None, Authenticate { headers: req.headers.clone(), \
         ..Authenticate::default() }).await?;\n\
         json_response(StatusCode::OK, &Document::new().with(\"isAdmin\", \
         part_of(&source.permissions).prop(\"canAccessAdmin\")))"
    );
}

#[test]
fn the_local_api_has_another_name() {
    assert_eq!(
        body(
            &ENDPOINT,
            "const rule = async (req) => {
                const local = req.payload as unknown as { delete: (options: unknown) => Promise<void> }
                await local.delete({ collection: 'posts', id: 1 })
                return Response.json({})
            }"
        ),
        "req.cms.delete_by_id(DeleteById::new(\"posts\", 1_i64)).await?;\n\
         json_response(StatusCode::OK, &json!({}))"
    );
}

#[test]
fn a_function_fills_the_list_it_is_given() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const collect = (node, path, found) => {
                if (node.type) found.push({ path, type: node.type })
                for (const child of node.children ?? []) collect(child, `${path}.${node.type}`, found)
            }
            const rule = ({ data }) => {
                const found = []
                collect(data.content, 'content', found)
                return { found }
            }"
        ),
        "fn collect(node: Option<&Value>, path: Option<&Value>, found: &mut Option<Value>) {\n\
         if node.prop(\"type\").is_truthy() {\n\
         found.append(Document::new().with(\"path\", path).with(\"type\", \
         node.prop(\"type\")));\n\
         }\n\
         for child in node.prop(\"children\").defined_or(json!([])).each().iter() {\n\
         collect(Some(child), Some(&Value::from(format!(\"{}.{}\", path.to_text(), \
         node.prop(\"type\").to_text()))), found);\n\
         }\n\
         }\n\
         let mut found: Option<Value> = Some(json!([]));\n\
         collect(args.data.prop(\"content\"), Some(&Value::from(\"content\")), &mut found);\n\
         Some(Document::new().with(\"found\", &found))"
    );
}

#[test]
fn a_function_counts_in_the_object_it_is_given() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const change = (value, own) => {
                if (value !== own.from) return value
                own.count++
                return own.to
            }
            const changeAll = (node, own) => {
                if (Array.isArray(node)) return node.map((child) => changeAll(child, own))
                return change(node, own)
            }
            const rule = ({ data }) => {
                const own = { count: 0, from: 'a', to: 'b' }
                const next = changeAll(data.names, own)
                return { count: own.count, next }
            }"
        ),
        "fn change_all(node: Option<&Value>, own: &mut Document) -> Option<Value> {\n\
         if node.is_array() {\n\
         return node.list().map(|items| items.iter().map(|child| change_all(Some(child), \
         own)).collect::<Value>());\n\
         }\n\
         if !node.is(own.prop(\"from\")) {\n\
         return node.cloned();\n\
         }\n\
         let value = add(own.prop(\"count\"), 1);\n\
         own.assign(\"count\", value);\n\
         own.prop(\"to\").cloned()\n\
         }\n\
         let mut own = document! { \"count\": 0, \"from\": \"a\", \"to\": \"b\" };\n\
         let next = change_all(args.data.prop(\"names\"), &mut own);\n\
         Some(Document::new().with(\"count\", own.prop(\"count\")).with(\"next\", &next))"
    );
}

#[test]
fn a_function_gives_null_and_never_nothing() {
    assert_eq!(
        body(
            &BEFORE_CHANGE,
            "const idOf = (value: unknown): null | number => {
                if (typeof value === 'number') return value
                if (value && typeof value === 'object' && 'id' in value) return Number(value.id)
                return null
            }
            const rule = ({ data }) => ({ ids: data.items.map(idOf).filter((id) => id !== null) })"
        ),
        "fn id_of(value: Option<&Value>) -> Option<Value> {\n\
         if value.type_of() == \"number\" {\n\
         return value.cloned();\n\
         }\n\
         if value.is_truthy() && value.type_of() == \"object\" && value.has(\"id\") {\n\
         return value.prop(\"id\").to_number().to_json();\n\
         }\n\
         Some(Value::Null)\n\
         }\n\
         Some(Document::new().with(\"ids\", args.data.prop(\"items\").list().map(|items| \
         items.iter().map(|item| id_of(Some(item))).collect::<Value>()).list().map(|items| \
         items.iter().filter(|id| !id.is_null()).cloned().collect::<Value>())))"
    );
}
