use cargohold::{
    Authenticate, Cms, Document, Endpoint, Find, LocalApi, Req, Response, Result, Value, Where,
    http::StatusCode,
    js::{
        Append, Assign, Connections, Js, Prop, Sql, When, access_results, add, count_of,
        listed_blocks, listed_localization, part_of, sql, sql_list, sql_number, user_of,
    },
    json, json_response,
};

async fn titles_for(
    cms: &Cms,
    as_: Option<&Value>,
    title: Option<&Value>,
) -> Result<Option<Value>> {
    let is_first = as_.is("club");
    let access_override_access = is_first;
    let access_user = if is_first {
        None
    } else {
        as_.prop("user").cloned()
    };
    let where_ = if title.is_truthy() {
        Some(Value::from(Document::new().with(
            "title",
            Document::new().with("not_equals", title.or_null()),
        )))
    } else {
        Some(json!({}))
    };
    let mut titles: Option<Value> = Some(json!([]));
    let mut page: Option<Value> = Some(json!(1));
    loop {
        let found = cms
            .find(
                Find::new("news")
                    .depth(0)
                    .limit(2)
                    .when_some(count_of(&page), |query, own| query.page(own))
                    .sort(["title", "id"])
                    .filter(Where::from(where_.to_object()))
                    .override_access(access_override_access)
                    .user(user_of(&access_user)),
            )
            .await?;
        titles.append_all(
            found
                .docs
                .iter()
                .map(|own| Some(Value::from(own.prop("title").to_text())))
                .collect::<Value>(),
        );
        if !found.info.has_next_page {
            return Ok(titles);
        }
        page = Some(add(&page, 1));
    }
}

pub fn titles() -> Endpoint {
    Endpoint::get("/titles", titles_handler)
}

async fn titles_handler(req: Req) -> Result<Response> {
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "all",
                titles_for(&req.cms, Some(&Value::from("club")), None).await?,
            )
            .with(
                "own",
                titles_for(
                    &req.cms,
                    Some(&Value::from(Document::new().with("user", &req.user))),
                    None,
                )
                .await?,
            )
            .with(
                "some",
                titles_for(
                    &req.cms,
                    Some(&Value::from("club")),
                    Some(&Value::from(req.query.prop("without").to_text())),
                )
                .await?,
            ),
    )
}

fn filters_of(query: Option<&Value>) -> (Sql, Sql) {
    let mut where_: Vec<Sql> = vec![sql(r#""name" IS NOT NULL"#, [])];
    let mut having: Vec<Sql> = vec![sql("count(*) > 0", [])];
    if query.prop("name").is_truthy() {
        where_.push(sql(r#""name" <> $1"#, [query.prop("name").cloned()]));
    }
    if query.prop("least").is_truthy() {
        having.push(sql(
            r#"sum("stock") >= $1"#,
            [sql_number(query.prop("least").to_number())],
        ));
    }
    (
        sql_list(having.clone(), &sql(" AND ", [])),
        sql_list(where_.clone(), &sql(" AND ", [])),
    )
}

pub fn totals() -> Endpoint {
    Endpoint::get("/totals", totals_handler)
}

async fn totals_handler(req: Req) -> Result<Response> {
    let parts = filters_of(req.query.to_json().as_ref());
    let having = parts.0;
    let where_ = parts.1;
    let source = req
        .cms
        .drizzle()
        .execute(
            sql(
                r#"SELECT length("name") AS size, sum("stock")::int AS stock FROM "goods" WHERE "#,
                [],
            )
            .then(where_.clone())
            .then(sql(" GROUP BY 1 HAVING ", []))
            .then(having.clone())
            .then(sql(" ORDER BY 1", [])),
        )
        .await?;
    json_response(StatusCode::OK, &source.prop("rows"))
}

fn settings_of(cms: &Cms) -> Option<Value> {
    let localization = listed_localization(&cms.config).truthy_or(Value::Null);
    let codes = if localization.is_truthy() {
        localization.prop("localeCodes").cloned()
    } else {
        Some(json!([]))
    };
    let blocks = listed_blocks(&cms.config)
        .defined_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .map(|block| block.prop("slug").cloned())
                .collect::<Value>()
        });
    Some(Value::from(
        Document::new()
            .with("blocks", &blocks)
            .with("codes", &codes)
            .with("first", localization.prop("defaultLocale"))
            .with("locales", localization.prop("locales")),
    ))
}

pub fn settings() -> Endpoint {
    Endpoint::get("/settings", |req: Req| {
        json_response(StatusCode::OK, &settings_of(&req.cms))
    })
}

pub fn rights() -> Endpoint {
    Endpoint::get("/rights", rights_handler)
}

async fn rights_handler(req: Req) -> Result<Response> {
    let source = access_results(&req).await?;
    let source_2 = req
        .cms
        .auth(
            None,
            Authenticate {
                headers: req.headers.clone(),
                ..Authenticate::default()
            },
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("canAccessAdmin", source.prop("canAccessAdmin"))
            .with("globals", source.prop("globals"))
            .with(
                "isSame",
                part_of(&source_2.permissions)
                    .prop("canAccessAdmin")
                    .is(source.prop("canAccessAdmin")),
            )
            .with("news", source.prop("collections").prop("news"))
            .with(
                "users",
                source.prop("collections").prop("users").prop("fields"),
            ),
    )
}
