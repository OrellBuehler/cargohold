use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use oxc::{
    allocator::Allocator,
    ast::ast::{
        BindingPattern, Declaration, Expression, FunctionBody, Program, Statement, TemplateLiteral,
    },
    parser::Parser,
    span::{GetSpan, SourceType},
};

use crate::{
    Result,
    emit::Left,
    json::literal,
    module::dedent as lines,
    rust::{quote, write},
};

const EMPTY: &str = "    // Migration code\n    Ok(())\n";

pub struct Migrations {
    pub module: Vec<String>,
    pub list: Vec<Migration>,
}

pub struct Migration {
    pub name: String,
    pub code: String,
    pub left: Vec<(&'static str, String)>,
    snapshot: Option<PathBuf>,
}

enum Step {
    Script(String),
    Predefined(String),
    Note(&'static str),
    Other { at: String, text: String },
}

pub fn find(root: &Path, folder: Option<&str>) -> Option<PathBuf> {
    let candidates = match folder {
        Some(folder) => vec![folder],
        None => vec!["src/migrations", "migrations"],
    };
    candidates
        .into_iter()
        .map(|folder| root.join(folder))
        .find(|folder| folder.is_dir())
}

pub fn read(root: &Path, folder: &Path) -> Result<Vec<Migration>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<std::io::Result<_>>()?;
    files.sort();
    let is_migration = |file: &PathBuf| {
        let extension = file.extension().and_then(|extension| extension.to_str());
        matches!(extension, Some("ts" | "js")) && file.file_stem().is_some_and(|n| n != "index")
    };
    files
        .iter()
        .filter(|file| is_migration(file))
        .map(|file| migration(root, file))
        .collect()
}

fn migration(root: &Path, path: &Path) -> Result<Migration> {
    let source = fs::read_to_string(path)?;
    let place = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
    let kind = SourceType::from_path(path).map_err(|error| error.to_string())?;
    let (code, left) = convert(&source, kind, &place)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let snapshot = path.with_extension("json");
    Ok(Migration {
        name: name.split('.').next().unwrap_or_default().into(),
        code,
        left,
        snapshot: snapshot.is_file().then_some(snapshot),
    })
}

fn convert(
    source: &str,
    kind: SourceType,
    place: &str,
) -> Result<(String, Vec<(&'static str, String)>)> {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, kind).parse();
    if let Some(error) = parsed.diagnostics.first() {
        return Err(format!("{place}: {error}").into());
    }
    let mut left = Vec::new();
    let mut functions = Vec::new();
    for name in ["up", "down"] {
        let steps = function(&parsed.program, name)
            .map(|body| steps(body, source, place))
            .unwrap_or_default();
        left.extend(steps.iter().filter_map(|step| match step {
            Step::Other { at, .. } => Some((name, at.clone())),
            _ => None,
        }));
        functions.push(render(name, &steps));
    }
    let functions = functions.join("\n");
    let mut imports = vec!["Req", "Result"];
    if !left.is_empty() {
        imports.insert(0, "Error");
    }
    if functions.contains("PredefinedMigration::") {
        imports.push("db::PredefinedMigration");
    }
    let code = format!("use cargohold::{{{}}};\n\n{functions}", imports.join(", "));
    Ok((code, left))
}

fn function<'e, 'a>(program: &'e Program<'a>, name: &str) -> Option<&'e FunctionBody<'a>> {
    program.body.iter().find_map(|statement| {
        let Statement::ExportDeclaration(export) = statement else {
            return None;
        };
        match &export.declaration {
            Declaration::FunctionDeclaration(function)
                if function.id.as_ref().is_some_and(|id| id.name == name) =>
            {
                function.body.as_deref()
            }
            Declaration::VariableDeclaration(variables) => {
                let declarator = variables.declarations.iter().find(|declarator| {
                    matches!(&declarator.id, BindingPattern::BindingIdentifier(id) if id.name == name)
                })?;
                match declarator.init.as_ref()?.get_inner_expression() {
                    Expression::ArrowFunctionExpression(arrow) => arrow.body.as_function_body(),
                    Expression::FunctionExpression(function) => function.body.as_deref(),
                    _ => None,
                }
            }
            _ => None,
        }
    })
}

fn steps(body: &FunctionBody<'_>, source: &str, place: &str) -> Vec<Step> {
    let mut steps: Vec<Step> = Vec::new();
    let mut end = 0;
    let is_blocks_as_json = body
        .statements
        .iter()
        .any(|statement| blocks_step(statement) == Some("getBlocksToJsonMigrator"));
    for statement in &body.statements {
        let span = statement.span();
        let blocks = blocks_step(statement).filter(|_| is_blocks_as_json);
        let step = match (blocks, steps.last()) {
            (Some("migrateEntitiesFromTempFolder"), Some(Step::Script(sql))) => {
                let step = Step::Predefined(blocks_as_json(sql));
                steps.pop();
                Some(step)
            }
            (Some("migrateEntitiesFromTempFolder"), _) => None,
            (Some(_), _) => {
                end = span.end as usize;
                continue;
            }
            (None, _) => predefined(statement),
        };
        if let Some(step) = step {
            let is_same = matches!((steps.last(), &step),
                (Some(Step::Predefined(last)), Step::Predefined(own)) if last == own);
            if !is_same {
                steps.push(step);
            }
            end = span.end as usize;
            continue;
        }
        match (script(statement), steps.last_mut()) {
            (Some(sql), Some(Step::Script(previous))) => {
                if !previous.ends_with(';') {
                    previous.push(';');
                }
                previous.push('\n');
                previous.push_str(&sql);
            }
            (Some(sql), _) => steps.push(Step::Script(sql)),
            (None, Some(Step::Other { text, .. })) => {
                text.push_str(&source[end..span.end as usize]);
            }
            (None, _) => {
                let line = source[..span.start as usize].matches('\n').count() + 1;
                steps.push(Step::Other {
                    at: format!("{place}:{line}"),
                    text: source[span.start as usize..span.end as usize].into(),
                });
            }
        }
        end = span.end as usize;
    }
    steps
}

fn blocks_step<'e>(statement: &'e Statement<'_>) -> Option<&'e str> {
    let call = match statement {
        Statement::VariableDeclaration(variables) => match variables.declarations.as_slice() {
            [declarator] => declarator.init.as_ref()?,
            _ => return None,
        },
        Statement::ExpressionStatement(statement) => &statement.expression,
        _ => return None,
    };
    let call = match call.get_inner_expression() {
        Expression::AwaitExpression(wait) => wait.argument.get_inner_expression(),
        other => other,
    };
    let Expression::CallExpression(call) = call else {
        return None;
    };
    let name = call.callee_name()?;
    let is_step = matches!(
        name,
        "collectAndSaveEntitiesToBatches"
            | "getBlocksToJsonMigrator"
            | "info"
            | "migrateEntitiesFromTempFolder"
            | "setTempFolder"
    );
    is_step.then_some(name)
}

fn blocks_as_json(sql: &str) -> String {
    let (before, after): (Vec<&str>, Vec<&str>) =
        sql.lines().partition(|line| line.contains(" ADD COLUMN "));
    format!(
        "PredefinedMigration::BlocksAsJson {{\n        before: {}\n        .into(),\n        \
         after: {}\n        .into(),\n    }}",
        raw(&before.join("\n")),
        raw(&after.join("\n")),
    )
}

fn predefined(statement: &Statement<'_>) -> Option<Step> {
    let Statement::ExpressionStatement(statement) = statement else {
        return None;
    };
    let Expression::AwaitExpression(wait) = &statement.expression else {
        return None;
    };
    let Expression::CallExpression(call) = wait.argument.get_inner_expression() else {
        return None;
    };
    let Expression::Identifier(name) = call.callee.get_inner_expression() else {
        return None;
    };
    let option = |name: &str| {
        let options = call.arguments.first()?.as_expression()?;
        let Expression::ObjectExpression(options) = options.get_inner_expression() else {
            return None;
        };
        options.properties.iter().find_map(|property| {
            let property = property.as_property()?;
            let is_named = property.key.static_name().is_some_and(|own| own == name);
            is_named.then_some(&property.value)
        })
    };
    let migration = match name.name.as_str() {
        "migrateSQLRowIDs" => {
            let plan = serde_json::to_string_pretty(&literal(option("plan")?)?).ok()?;
            format!(
                "RowIds {{\n        plan: {}\n        .into(),\n    }}",
                raw(&plan)
            )
        }
        "migrateSizesToVariants"
        | "migratePostgresSizesToVariants"
        | "migrateSqliteSizesToVariants" => match option("direction") {
            None => "SizesToVariants".into(),
            Some(direction) => match literal(direction)?.as_str()? {
                "up" => "SizesToVariants".into(),
                "down" => "VariantsToSizes".into(),
                _ => return None,
            },
        },
        "migrateLocalizeStatus"
        | "migratePostgresLocalizeStatus"
        | "migrateSqliteLocalizeStatus" => "LocalizeStatus".into(),
        "migrateRelationshipsV2_V3" => "RelationshipsV2V3".into(),
        "migrateVersionsV1_V2" => "VersionsV1V2".into(),
        "migratePostgresV2toV3" => {
            return Some(Step::Note(
                "Moved the relationships of Payload 2, which newer databases do not have.",
            ));
        }
        _ => return None,
    };
    Some(Step::Predefined(format!(
        "PredefinedMigration::{migration}"
    )))
}

fn script(statement: &Statement<'_>) -> Option<String> {
    let Statement::ExpressionStatement(statement) = statement else {
        return None;
    };
    let Expression::AwaitExpression(wait) = &statement.expression else {
        return None;
    };
    let Expression::CallExpression(call) = wait.argument.get_inner_expression() else {
        return None;
    };
    let Expression::StaticMemberExpression(method) = call.callee.get_inner_expression() else {
        return None;
    };
    let database = match method.object.get_inner_expression() {
        Expression::Identifier(name) => name.name.as_str(),
        Expression::StaticMemberExpression(member) => member.property.name.as_str(),
        _ => return None,
    };
    let runs = matches!(method.property.name.as_str(), "execute" | "run");
    let [argument] = call.arguments.as_slice() else {
        return None;
    };
    if !runs || !matches!(database, "db" | "drizzle") {
        return None;
    }
    let text = match argument.as_expression()?.get_inner_expression() {
        Expression::TaggedTemplateExpression(tagged) => {
            let is_sql = matches!(&tagged.tag, Expression::Identifier(tag) if tag.name == "sql");
            constant(&tagged.quasi).filter(|_| is_sql)?
        }
        Expression::CallExpression(raw) if raw.callee.is_specific_member_access("sql", "raw") => {
            match raw
                .arguments
                .first()?
                .as_expression()?
                .get_inner_expression()
            {
                Expression::StringLiteral(text) => text.value.as_str()?.into(),
                Expression::TemplateLiteral(template) => constant(template)?,
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(dedent(&text))
}

fn constant(template: &TemplateLiteral<'_>) -> Option<String> {
    match template.quasis.as_slice() {
        [text] => Some(text.value.cooked.as_ref()?.as_str()?.into()),
        _ => None,
    }
}

fn dedent(text: &str) -> String {
    let text = text.trim();
    let spans_lines = |line: &str| line.matches('\'').count() % 2 == 1 || line.contains("$$");
    if text.lines().any(spans_lines) {
        return text.into();
    }
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.strip_prefix("  ").unwrap_or(line).trim_end())
        .collect();
    lines.join("\n")
}

fn raw(text: &str) -> String {
    let mut marks = String::from("#");
    while text.contains(&format!("\"{marks}")) {
        marks.push('#');
    }
    format!("r{marks}\"\n{text}\n\"{marks}")
}

fn render(name: &str, steps: &[Step]) -> String {
    let mut body = String::new();
    for (number, step) in steps.iter().enumerate() {
        let is_last = number + 1 == steps.len();
        let end = if is_last { "\n" } else { "?;\n" };
        match step {
            Step::Script(sql) => {
                body.push_str(&format!(
                    "    req.execute_script(\n        {},\n    )\n    .await{end}",
                    raw(sql)
                ));
            }
            Step::Predefined(migration) => {
                body.push_str(&format!(
                    "    req.predefined_migration({migration})\n    .await{end}"
                ));
            }
            Step::Note(text) => {
                let end = if is_last { "    Ok(())\n" } else { "" };
                body.push_str(&format!("    // {text}\n{end}"));
            }
            Step::Other { at, text } => {
                body.push_str(&format!("    // Not ported yet: {at}\n    //\n"));
                for line in lines(text) {
                    body.push_str(format!("    // {line}").trim_end());
                    body.push('\n');
                }
                let kind = if is_last { "" } else { "::<(), _>" };
                body.push_str(&format!(
                    "    Err{kind}(Error::not_implemented({})){end}",
                    quote(at)
                ));
            }
        }
    }
    let uses_request = steps
        .iter()
        .any(|step| matches!(step, Step::Script(_) | Step::Predefined(_)));
    let request = if uses_request { "req" } else { "_req" };
    let body = if steps.is_empty() { EMPTY } else { &body };
    format!("pub async fn {name}({request}: Req) -> Result<()> {{\n{body}}}\n")
}

pub struct Written {
    pub kept: Vec<String>,
    pub left: Vec<Left>,
}

pub fn write_migrations(migrations: &Migrations, folder: &Path) -> Result<Written> {
    let mut kept = Vec::new();
    let mut left = Vec::new();
    for migration in &migrations.list {
        let path = folder.join(format!("{}.rs", migration.name));
        let own = fs::read_to_string(&path).ok();
        match &own {
            Some(own) if own != &migration.code => kept.push(format!("{}.rs", migration.name)),
            Some(_) => {}
            None => write(&path, &migration.code)?,
        }
        let code = own.as_ref().unwrap_or(&migration.code);
        let open = migration.left.iter().filter(|(_, at)| code.contains(at));
        left.extend(open.map(|(what, location)| Left {
            what: what.to_string(),
            location: location.clone(),
            reason: "needs to be written by hand",
            detail: None,
            blockers: Vec::new(),
            file: format!("{}/{}", migrations.module.join("/"), migration.name),
        }));
        let snapshot = folder.join(format!("{}.json", migration.name));
        if let Some(original) = &migration.snapshot
            && !snapshot.exists()
        {
            fs::copy(original, snapshot)?;
        }
    }
    let mut names = BTreeSet::new();
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if let Some(name) = name.strip_suffix(".rs")
            && name != "mod"
        {
            names.insert(name.to_string());
        }
    }
    write(&folder.join("mod.rs"), &list(&names))?;
    Ok(Written { kept, left })
}

fn list(names: &BTreeSet<String>) -> String {
    let mut modules = String::new();
    let mut entries = String::new();
    for name in names {
        let module: String = name
            .chars()
            .map(|letter| match letter.is_ascii_alphanumeric() {
                true => letter.to_ascii_lowercase(),
                false => '_',
            })
            .collect();
        modules.push_str(&format!("#[path = \"{name}.rs\"]\nmod m{module};\n"));
        entries.push_str(&format!(
            "        Migration::new(\"{name}\", m{module}::up, m{module}::down),\n"
        ));
    }
    format!(
        "use cargohold::db::Migration;\n\n{modules}\n#[rustfmt::skip]\n\
         pub fn all() -> Vec<Migration> {{\n    vec![\n{entries}    ]\n}}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(source: &str) -> (String, usize) {
        let (code, left) = convert(source, SourceType::ts(), "src/migrations/a.ts").unwrap();
        (code, left.len())
    }

    #[test]
    fn sql_becomes_one_script() {
        let source = "import { MigrateUpArgs, sql } from '@payloadcms/db-postgres'
export async function up({ db }: MigrateUpArgs): Promise<void> {
  await db.execute(sql`
   CREATE TABLE \"a\" (
    \"id\" serial
  );`)
  await db.execute(sql.raw('DROP TABLE \"b\"'))
}
export async function down({ payload }: MigrateDownArgs): Promise<void> {
  // Migration code
}
";
        let expected = "use cargohold::{Req, Result};

pub async fn up(req: Req) -> Result<()> {
    req.execute_script(
        r#\"
CREATE TABLE \"a\" (
  \"id\" serial
);
DROP TABLE \"b\"
\"#,
    )
    .await
}

pub async fn down(_req: Req) -> Result<()> {
    // Migration code
    Ok(())
}
";
        assert_eq!(converted(source), (expected.into(), 0));
    }

    #[test]
    fn other_code_stops_the_migration() {
        let source = "export const up = async ({ payload, db }) => {
  await payload.create({
    collection: 'users',
  })
  await payload.db.drizzle.run(sql`SELECT '\"#'`)
  await db.execute(sql`SELECT ${1}`)
}
";
        let expected = "use cargohold::{Error, Req, Result};

pub async fn up(req: Req) -> Result<()> {
    // Not ported yet: src/migrations/a.ts:2
    //
    // await payload.create({
    //   collection: 'users',
    // })
    Err::<(), _>(Error::not_implemented(\"src/migrations/a.ts:2\"))?;
    req.execute_script(
        r##\"
SELECT '\"#'
\"##,
    )
    .await?;
    // Not ported yet: src/migrations/a.ts:6
    //
    // await db.execute(sql`SELECT ${1}`)
    Err(Error::not_implemented(\"src/migrations/a.ts:6\"))
}
";
        let (code, left) = converted(source);
        assert!(code.starts_with(expected), "{code}");
        assert_eq!(left, 2);
    }

    #[test]
    fn helpers_of_payload_become_predefined_migrations() {
        let source =
            "export async function up({ db, payload, req }: MigrateUpArgs): Promise<void> {
  await migrateSQLRowIDs({ db, plan: { tables: [{ name: 'a' }] } })
  await migratePostgresLocalizeStatus({ collectionSlug: 'a', db, payload, req, sql })
  await migratePostgresLocalizeStatus({ db, globalSlug: 'b', payload, req, sql })
  await migrateSizesToVariants({ db, payload })
}
export async function down({ db, payload }: MigrateDownArgs): Promise<void> {
  await migrateSizesToVariants({ db, direction: 'down', payload })
}
";
        let expected = "use cargohold::{Req, Result, db::PredefinedMigration};

pub async fn up(req: Req) -> Result<()> {
    req.predefined_migration(PredefinedMigration::RowIds {
        plan: r#\"
{
  \"tables\": [
    {
      \"name\": \"a\"
    }
  ]
}
\"#
        .into(),
    })
    .await?;
    req.predefined_migration(PredefinedMigration::LocalizeStatus)
    .await?;
    req.predefined_migration(PredefinedMigration::SizesToVariants)
    .await
}

pub async fn down(req: Req) -> Result<()> {
    req.predefined_migration(PredefinedMigration::VariantsToSizes)
    .await
}
";
        assert_eq!(converted(source), (expected.into(), 0));
    }

    #[test]
    fn blocks_move_to_json_in_one_step() {
        let source =
            "export async function up({ db, payload, req }: MigrateUpArgs): Promise<void> {
  const migrator = getBlocksToJsonMigrator(payload)
  migrator.setTempFolder(TEMP_FOLDER)
  await migrator.collectAndSaveEntitiesToBatches(req, { batchSize: BATCH_SIZE })

  await db.execute(sql`DROP TABLE \"posts_blocks_hero\";
ALTER TABLE \"posts\" ADD COLUMN \"layout\" jsonb;`)
  payload.logger.info('Executed blocks to JSON migration statements.')

  await migrator.migrateEntitiesFromTempFolder(req, { clearBatches: true })
}
export async function down({ payload, req }: MigrateDownArgs): Promise<void> {
  await migratePostgresV2toV3({ debug: false, payload, req })
}
";
        let expected = "use cargohold::{Req, Result, db::PredefinedMigration};

pub async fn up(req: Req) -> Result<()> {
    req.predefined_migration(PredefinedMigration::BlocksAsJson {
        before: r#\"
ALTER TABLE \"posts\" ADD COLUMN \"layout\" jsonb;
\"#
        .into(),
        after: r#\"
DROP TABLE \"posts_blocks_hero\";
\"#
        .into(),
    })
    .await
}

pub async fn down(_req: Req) -> Result<()> {
    // Moved the relationships of Payload 2, which newer databases do not have.
    Ok(())
}
";
        assert_eq!(converted(source), (expected.into(), 0));
    }

    #[test]
    fn text_over_several_lines_stays_as_it_is() {
        assert_eq!(dedent("\n  a 'b\n  c'\n  d"), "a 'b\n  c'\n  d");
    }

    #[test]
    fn the_list_names_each_migration() {
        let names = BTreeSet::from(["2026_a-B".to_string()]);
        let text = list(&names);
        assert!(text.contains("#[path = \"2026_a-B.rs\"]\nmod m2026_a_b;"));
        assert!(text.contains("Migration::new(\"2026_a-B\", m2026_a_b::up, m2026_a_b::down)"));
    }
}
