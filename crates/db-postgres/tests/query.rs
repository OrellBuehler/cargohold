mod common;

use cargohold::{
    Cms, Collection, Config, DatabaseError, Error, Result, Value,
    db::{Create, DbContext, Query, QueryResult},
    document, json, number, text,
};
use cargohold_db_postgres::Postgres;
use common::{start_app, with_database};

const TABLES: &str = "
    create type color as enum ('red', 'green');
    create type pair as (a int, b text);
    create table items (
        id serial primary key,
        name text unique not null,
        amount int check (amount < 100),
        color color default 'red',
        at timestamptz(3) default '2026-12-29 03:18:24.120+00'
    );
    insert into items (name, amount) values ('a', 1), ('b', 2), ('c', 3)";

async fn app(db: Postgres) -> Cms {
    let posts = Collection::new("posts")
        .versions(false)
        .field(text("title").unique())
        .field(number("amount"));
    let config = Config::new("secret", db).collection(posts);
    let cms = start_app(config).await.unwrap();
    let req = cms.request(cargohold::RequestOptions::default());
    req.execute_script(TABLES).await.unwrap();
    cms
}

async fn run(cms: &Cms, sql: &str) -> Result<QueryResult> {
    cms.db.query(&DbContext::default(), Query::new(sql)).await
}

fn failure(result: Result<impl std::fmt::Debug>) -> DatabaseError {
    result.unwrap_err().database_error().unwrap().clone()
}

#[test]
fn gives_values_like_drizzle() {
    with_database("query_values", async |db| {
        let cms = app(db).await;
        for (sql, expected) in [
            ("true", json!(true)),
            ("1::int2", json!(1)),
            ("2::int4", json!(2)),
            ("3::oid", json!(3)),
            ("4::int8", json!("4")),
            ("0.1::float4", json!(0.1)),
            ("2::float8", json!(2)),
            ("1e21::float8", json!(1e21)),
            ("'NaN'::float8", json!(null)),
            ("1.50::numeric", json!("1.50")),
            ("'NaN'::numeric", json!("NaN")),
            (
                "'{\"a\":1.0,\"b\":[1e2]}'::json",
                json!({ "a": 1, "b": [100] }),
            ),
            (
                "'{\"a\":1.0,\"b\":null}'::jsonb",
                json!({ "a": 1, "b": null }),
            ),
            ("'null'::jsonb", json!(null)),
            ("'x'::varchar(3)", json!("x")),
            ("'x'::char(3)", json!("x  ")),
            ("'x'::name", json!("x")),
            ("'x'::\"char\"", json!("x")),
            (
                "'2026-12-29 03:18:24.120+00'::timestamptz",
                json!("2026-12-29 03:18:24.12+00"),
            ),
            (
                "'2026-12-29 03:18:24.1'::timestamp",
                json!("2026-12-29 03:18:24.1"),
            ),
            ("'infinity'::timestamptz", json!("infinity")),
            ("'2026-12-29'::date", json!("2026-12-29")),
            ("'03:04:05.5'::time", json!("03:04:05.5")),
            ("'1 day 2 hours'::interval", json!("1 day 02:00:00")),
            (
                "'8c1b4b0e-7b43-4d43-9b9e-6a4a7a4b7a10'::uuid",
                json!("8c1b4b0e-7b43-4d43-9b9e-6a4a7a4b7a10"),
            ),
            ("'red'::color", json!("red")),
            ("pg_sleep(0)", json!("")),
            ("'1.2.3.4'::inet", json!("1.2.3.4")),
            ("'[1,5)'::int4range", json!("[1,5)")),
            ("'101'::bit(3)", json!("101")),
            ("'<a/>'::xml", json!("<a/>")),
            ("to_tsvector('english', 'hello')", json!("'hello':1")),
            ("'pg_class'::regclass", json!("pg_class")),
            ("row(1, 'x')::pair", json!("(1,x)")),
            ("array[true, null]", json!([true, null])),
            ("array[[1, 2], [3, 4]]::int4[]", json!([[1, 2], [3, 4]])),
            ("'{}'::int4[]", json!([])),
            ("array[1, 2]::int8[]", json!(["1", "2"])),
            ("array[1.5, 2]::float8[]", json!([1.5, 2])),
            ("array[1.50, 2]::numeric[]", json!("{1.50,2}")),
            ("array['{\"a\":1}']::jsonb[]", json!([{ "a": 1 }])),
            (
                "array['a', 'b,\"c\"', null]::text[]",
                json!(["a", "b,\"c\"", null]),
            ),
            ("array['03:04:05', null]::time[]", json!(["03:04:05", null])),
            ("array['red']::color[]", json!("{red}")),
            ("array['2026-12-29']::date[]", json!("{2026-12-29}")),
            ("null::int8", json!(null)),
        ] {
            let result = run(&cms, &format!("select {sql} as v")).await.unwrap();
            assert_eq!(json!(result.rows), json!([{ "v": expected }]), "{sql}");
            assert_eq!(result.row_count, 1);
        }
        let params = Query::new(
            "select $1::text[] as a, $2::int[] as b, $3::jsonb as c, $4::numeric as d, $5 as e, $6::text as f",
        );
        let params = params.params([
            json!(["a", "b\"c\\", null, 1]),
            json!([[1, 2], [3, 4]]),
            json!({ "a": [1] }),
            json!(1.5),
            json!("x"),
            Value::Null,
        ]);
        let result = cms.db.query(&DbContext::default(), params).await.unwrap();
        assert_eq!(
            json!(result.rows),
            json!([{
                "a": ["a", "b\"c\\", null, "1"], "b": [[1, 2], [3, 4]], "c": { "a": [1] },
                "d": "1.5", "e": "x", "f": null,
            }])
        );
        let many = "select n as a, n::numeric as b, null::date as c, n::int2 as a \
                    from generate_series(1, 10001) n";
        let result = run(&cms, many).await.unwrap();
        assert_eq!(result.row_count, 10001);
        assert_eq!(
            json!(result.rows.last()),
            json!({ "a": 10001, "b": "10001", "c": null })
        );
    });
}

#[test]
fn runs_any_statement_and_counts_rows() {
    with_database("query_statements", async |db| {
        let cms = app(db).await;
        for (sql, rows, count) in [
            (
                "-- first\nselect id, name from items order by id limit 1",
                json!([{ "id": 1, "name": "a" }]),
                1,
            ),
            (
                "(select 1 as a) union (select 2) order by a;",
                json!([{ "a": 1 }, { "a": 2 }]),
                2,
            ),
            (
                "with x as (select 1 as id) update items set amount = 9 from x \
                 where items.id = x.id returning items.id, color, at",
                json!([{ "id": 1, "color": "red", "at": "2026-12-29 03:18:24.12+00" }]),
                1,
            ),
            (
                "with x as (update items set amount = 8 returning id) select count(*) from x",
                json!([{ "count": "3" }]),
                1,
            ),
            ("update items set amount = 5", json!([]), 3),
            ("insert into items (name) values ('d'), ('e')", json!([]), 2),
            ("delete from items where name = 'd'", json!([]), 1),
            ("select 'returning' as a", json!([{ "a": "returning" }]), 1),
            ("select * from items where false", json!([]), 0),
            ("create table others (id int)", json!([]), 0),
        ] {
            let result = run(&cms, sql).await.unwrap();
            assert_eq!(json!(result.rows), rows, "{sql}");
            assert_eq!(result.row_count, count, "{sql}");
        }
    });
}

#[test]
fn uses_the_transaction() {
    with_database("query_transactions", async |db| {
        let cms = app(db).await;
        let begin = async || {
            let id = cms.db.begin_transaction().await.unwrap();
            let ctx = DbContext {
                transaction: id.clone(),
                ..DbContext::default()
            };
            (id.unwrap(), ctx)
        };
        let insert = |name: &str| {
            Query::new("insert into items (name) values ($1) returning color").params([name])
        };
        let count = async || {
            let result = run(&cms, "select count(*) from items").await.unwrap();
            result.rows[0]["count"].clone()
        };
        let (id, ctx) = begin().await;
        let error = failure(cms.db.query(&ctx, insert("a")).await);
        assert_eq!(error.code, "23505");
        assert!(cms.db.commit_transaction(&id).await.is_err());
        assert_eq!(count().await, "3");
        let (id, ctx) = begin().await;
        cms.db.query(&ctx, insert("d")).await.unwrap();
        assert_eq!(count().await, "3");
        cms.db.commit_transaction(&id).await.unwrap();
        assert_eq!(count().await, "4");
    });
}

#[test]
fn keeps_the_code_of_errors() {
    with_database("query_errors", async |db| {
        let cms = app(db).await;
        assert_eq!(
            failure(run(&cms, "insert into items (name) values ('a')").await),
            DatabaseError {
                code: "23505".into(),
                message: "duplicate key value violates unique constraint \"items_name_key\"".into(),
                constraint: Some("items_name_key".into()),
                detail: Some("Key (name)=(a) already exists.".into()),
                table: Some("items".into()),
            }
        );
        let raise = "do $$ begin raise exception 'no way' using errcode = 'P0042'; end $$";
        let expected = DatabaseError {
            code: "P0042".into(),
            message: "no way".into(),
            ..DatabaseError::default()
        };
        assert_eq!(failure(run(&cms, raise).await), expected);
        let selec = run(&cms, "selec 1").await.unwrap_err();
        assert_eq!(selec.message, "syntax error at or near \"selec\"");
        assert_eq!(selec.database_error().unwrap().code, "42601");

        let limit = "alter table posts add constraint small check (amount < 10)";
        run(&cms, limit).await.unwrap();
        let create = async |data| {
            let ctx = DbContext::default();
            cms.db.create(&ctx, Create::new("posts", data)).await
        };
        let error = failure(create(document! { "title": "a", "amount": 10 }).await);
        assert_eq!(error.code, "23514");
        assert_eq!(error.constraint.as_deref(), Some("small"));
        create(document! { "title": "a" }).await.unwrap();
        let taken: Error = create(document! { "title": "a" }).await.unwrap_err();
        assert!(taken.is("ValidationError"));
    });
}
