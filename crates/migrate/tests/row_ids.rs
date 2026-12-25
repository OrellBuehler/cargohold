use std::{env, fs, sync::Arc};

use cargohold::{
    Config, Database, Document, Result, Value,
    db::{DbContext, Execute, ExecuteScript, PredefinedMigration, Prompt},
    postgres, sanitize,
};
use cargohold_migrate::{Mode, Plan, Snapshot, changes, read, row_id_plan, sql};
use cargohold_sql::IdColumn;

#[test]
fn plans_row_ids_like_payload_with_drizzle_kit() {
    let Ok(file) = env::var("DRIZZLE_KIT_CASES") else {
        return;
    };
    let cases = fs::read_to_string(file).unwrap();
    let mut different = 0;
    let mut kinds = [0; 3];
    for line in cases.lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let snapshot = |name: &str| Snapshot::from_json(&case[name].to_string()).unwrap();
        let id = match case["idType"].as_str().unwrap() {
            "uuid" => IdColumn::Uuid,
            "uuidv7" => IdColumn::UuidV7,
            _ => IdColumn::Serial,
        };
        let seed = &case["seed"];
        let is_same = match row_id_plan(&snapshot("before"), &snapshot("after"), id) {
            Err(error) => {
                kinds[0] += 1;
                let error = error.to_string();
                let is_same = case["error"] == *error.trim_start_matches("APIError: ");
                if !is_same {
                    println!("--- {seed}, ours\n{error}\n--- theirs\n{}", case["error"]);
                }
                is_same
            }
            Ok((ours, plan)) => {
                kinds[1 + usize::from(plan.is_some())] += 1;
                let plan = plan.map(|plan| serde_json::to_value(plan).unwrap());
                let theirs = case.get("plan").cloned();
                if plan != theirs {
                    println!("--- {seed}, plans differ\n{plan:?}\n--- theirs\n{theirs:?}");
                }
                let same_tables = case.get("snapshot").is_some() && ours == snapshot("snapshot");
                if !same_tables {
                    println!("--- {seed}, snapshots differ {}", case["error"]);
                }
                plan == theirs && same_tables
            }
        };
        different += usize::from(!is_same);
    }
    let [errors, without, with] = kinds;
    println!("{errors} errors, {without} without rows, {with} plans");
    assert_eq!(different, 0);
}

#[derive(Debug)]
struct AllNew;

impl Prompt for AllNew {
    fn confirm(&self, _question: &str) -> Result<bool> {
        Ok(true)
    }

    fn choose(&self, _question: &str, _answers: &[String]) -> Result<usize> {
        Ok(0)
    }
}

const ROWS: &str = "
insert into write_input (id) values (1), (2);
insert into write_input_blocks_content (id, _parent_id, _path, _order)
    select format('%s-block-%s', parent, 6 - n), parent, 'layout', n
    from generate_series(1, 2) parent, unnest(array[3, 1, 5, 2, 4]) n;
insert into write_input_blocks_content_items (id, _parent_id, _order, settings_label)
    select format('%s-item-%s', id, 6 - n), id, n, format('Label for %s %s', id, n)
    from write_input_blocks_content, unnest(array[5, 2, 4, 1, 3]) n;
insert into write_input_blocks_content_items_locales (_parent_id, _locale, translations_label)
    select id, l::_locales, format('%s: %s', l, id)
    from write_input_blocks_content_items, unnest(array['en', 'es']) l;
insert into row_id_storage (id) values (1);
insert into row_id_storage_items (_order, _parent_id, id, label) values (1, 1, 'public-id', 'One');
insert into row_id_storage_numeric_items (_order, _parent_id, id, label) values (1, 1, 0, 'Zero');
insert into posts (id, title) values (1, 'Nested blocks');
insert into posts_blocks_block_third (_parent_id, _path, _order, id)
    select 1, 'blocks', n, 'outer-' || 6 - n from generate_series(1, 5) n;
insert into posts_blocks_block_fourth (_parent_id, _path, _order, id)
    select 1, format('blocks.%s.nested', o - 1), n, format('middle-%s-%s', o, 3 - n)
    from generate_series(1, 5) o, generate_series(1, 2) n;";

fn owners(id: &str) -> String {
    format!(
        "select b._parent_id as document, b.{id} as block, b._order as block_order, i.{id} as item,
            i._order as item_order, i.settings_label, t._locale::text as locale, t.translations_label
        from write_input_blocks_content b
        join write_input_blocks_content_items i on i._parent_id = b.id
        join write_input_blocks_content_items_locales t on t._parent_id = i.id
        order by b._parent_id, b._order, i._order, t._locale"
    )
}

fn others(id: &str) -> String {
    format!(
        "select 1 as kind, _order, _path, {id}::text as id, '' as label
            from posts_blocks_block_third
        union all select 2, _order, _path, {id}::text, '' from posts_blocks_block_fourth
        union all select 3, _order, '', {id}::text, label from row_id_storage_items
        union all select 4, _order, '', {id}::text, label from row_id_storage_numeric_items
        order by 1, 3, 2"
    )
}

#[tokio::test]
async fn updates_a_version_3_database_with_drizzle_kit() {
    let Ok(file) = env::var("DRIZZLE_KIT_CASES") else {
        return;
    };
    let cases = fs::read_to_string(file).unwrap();
    let case: Value = serde_json::from_str(cases.lines().next().unwrap()).unwrap();
    let Some(setup) = case["setup"].as_str() else {
        return;
    };
    let schemas = case["after"]["schemas"].as_object().unwrap();
    let schema = schemas.keys().next().map_or("public", String::as_str);
    let url = env::var("DATABASE_URL").unwrap();
    let url = format!("{url}?options=-csearch_path%3D{schema}%2Cextensions");
    let (config, db) = sanitize(Config::new("secret", postgres(url)))
        .await
        .unwrap();
    let db: Arc<dyn Database> = db.connect(Arc::new(config)).await.unwrap();
    let ctx = DbContext::default();
    let run = async |sql: &str| {
        db.execute_script(&ctx, ExecuteScript::new(sql))
            .await
            .unwrap()
    };
    let rows =
        async |sql: String| -> Vec<Document> { db.execute(&ctx, Execute::new(sql)).await.unwrap() };
    let snapshot = |name: &str| Snapshot::from_json(&case[name].to_string()).unwrap();
    run(setup).await;
    run(ROWS).await;
    let before = [rows(owners("id")).await, rows(others("id")).await];
    assert_eq!([before[0].len(), before[1].len()], [100, 17]);

    let plan = case["plan"].to_string();
    let migration = PredefinedMigration::RowIds { plan };
    db.predefined_migration(&ctx, migration).await.unwrap();
    let after = [rows(owners("_uuid")).await, rows(others("_uuid")).await];
    assert_eq!(before, after);

    let plan = async |to: &str| {
        let live = read(db.as_ref(), &ctx, schema).await.unwrap();
        let plan = Plan::new(db.as_ref(), &ctx, live, snapshot(to), Some(&AllNew)).await;
        plan.unwrap().statements
    };
    assert_eq!(plan("snapshot").await, Vec::<String>::new());
    run("drop table reserved_field_names_rels cascade").await;
    let mut converted = snapshot("snapshot");
    converted
        .tables
        .shift_remove(&format!("{schema}.reserved_field_names_rels"));
    let rest = changes(
        &converted,
        &snapshot("after"),
        Mode::Migration,
        Some(&AllNew),
    );
    let rest = sql(&rest.unwrap());
    run(&rest.join("\n")).await;
    println!("{} statements after the row IDs", rest.len());
    assert_eq!(plan("after").await, Vec::<String>::new());
    assert_eq!(rows(owners("_uuid")).await, before[0]);
}
