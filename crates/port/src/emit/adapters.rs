use oxc::{
    ast::{AstKind, ast::Expression},
    span::GetSpan,
};
use serde_json::Value;

use super::{
    Emitter, Item, Kind, Migrations, Scope, environment::NOTHING, join, module_path, reference,
};
use crate::{
    closure, migrations,
    rust::quote,
    shapes::{
        COLLATION, MONGODB, MONGODB_CLIENT, POOL, POSTGRES, REDIS_KV, RESEND, SMTP, SMTP_EMAIL,
        SQLITE,
    },
    translate::Output,
};

const OWN_ADAPTER: &str = "needs an adapter of your own";
const MAIL_SERVICES: &[(&str, &str, u16)] = &[
    ("brevo", "smtp-relay.brevo.com", 587),
    ("fastmail", "smtp.fastmail.com", 465),
    ("gmail", "smtp.gmail.com", 465),
    ("hotmail", "smtp-mail.outlook.com", 587),
    ("icloud", "smtp.mail.me.com", 587),
    ("infomaniak", "mail.infomaniak.com", 587),
    ("mailgun", "smtp.mailgun.org", 465),
    ("mailjet", "in.mailjet.com", 587),
    ("mailtrap", "live.smtp.mailtrap.io", 587),
    ("outlook365", "smtp.office365.com", 587),
    ("postmark", "smtp.postmarkapp.com", 2525),
    ("sendgrid", "smtp.sendgrid.net", 587),
    ("sendinblue", "smtp-relay.brevo.com", 587),
    ("yahoo", "smtp.mail.yahoo.com", 465),
    ("zoho", "smtp.zoho.com", 465),
];

impl<'e, 'a> Emitter<'e, 'a> {
    pub(super) fn adapter(&self, item: &'e Value) -> (String, &'e Value) {
        let call = match self.graph.item(item) {
            Item::Node(_, node) => node.call.as_ref(),
            _ => None,
        };
        let name = call.map_or(String::new(), |call| self.callee(call.site));
        let options = call.and_then(|call| call.args.first());
        (name, options.unwrap_or(&NOTHING))
    }

    fn reads_property(&self, parent: &Value, name: &str) -> bool {
        let found = self.property(parent, name);
        found.is_some_and(|(file, _, own)| self.project.reads_environment(file, own.span()))
    }

    pub(super) fn email(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let (adapter, options) = self.adapter(item);
        match adapter.as_str() {
            "nodemailerAdapter" => {
                let Some(site) = self.chosen_options(item) else {
                    return self.nodemailer(scope, options, path, out);
                };
                self.choose(scope, site, parent, path, out, |this, options, out| {
                    this.nodemailer(scope, options, path, out);
                });
            }
            "resendAdapter" => {
                if let Some((email, _)) = self.shape(scope, &RESEND, options, path) {
                    out.push_str(&format!("\n.email({email})"));
                }
            }
            _ => self.leave(scope, parent, path, "email", "has no counterpart yet"),
        }
    }

    fn chosen_options(&self, item: &'e Value) -> Option<usize> {
        let Item::Node(_, node) = self.graph.item(item) else {
            return None;
        };
        let site = node.call.as_ref()?.site;
        let AstKind::CallExpression(call) = self.project.kind(site) else {
            return None;
        };
        let options = call.arguments.first()?.as_expression()?;
        self.choice_at(self.project.sites[site].file, options)
    }

    fn nodemailer(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let is_given = |name: &str| {
            self.graph
                .get(options, name)
                .is_some_and(|own| !own.is_null())
        };
        let email = match is_given("transport") || is_given("transportOptions") {
            true => self.shape(scope, &SMTP_EMAIL, options, path),
            false => None,
        };
        let email = email.map_or("console_email()".into(), |(email, _)| email);
        out.push_str(&format!("\n.email({email})"));
    }

    pub(super) fn smtp_transport(
        &mut self,
        scope: &Scope,
        transport: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        if let Some(options) = self.graph.get(transport, "options")
            && self.graph.object(options).is_some()
        {
            return self.smtp(scope, options, path, out);
        }
        match self.smtp_address(parent) {
            Some(url) => out.push_str(&format!("\n.url({url})")),
            None => self.leave(scope, parent, path, "transport", OWN_ADAPTER),
        }
    }

    fn smtp_address(&mut self, parent: &'e Value) -> Option<String> {
        let (file, _, transport) = self.property(parent, "transport")?;
        let (file, transport) = self.followed(file, transport);
        let Expression::CallExpression(call) = transport else {
            return None;
        };
        let name = call.callee.get_member_expr()?.static_property_name()?;
        let url = call.arguments.first()?.as_expression()?;
        match name.as_str() == Some("createTransport") {
            true => closure::variable_text(self.project, file, url)
                .or_else(|| self.configured(file, url, Output::String)),
            false => None,
        }
    }

    pub(super) fn smtp(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let is_other = ["jsonTransport", "SES", "sendmail", "streamTransport"]
            .iter()
            .any(|name| self.graph.get(options, name).is_some());
        if is_other || self.graph.object(options).is_none() {
            return self.leave(scope, options, path, "", OWN_ADAPTER);
        }
        let has_login = self.graph.get(options, "auth").is_some();
        let skip: &[&str] = if has_login { &["requireTLS"] } else { &[] };
        self.setters(scope, SMTP, options, path, skip, out);
    }

    pub(super) fn smtp_login(
        &mut self,
        scope: &Scope,
        login: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        if self
            .graph
            .text(login, "type")
            .is_some_and(|kind| !kind.eq_ignore_ascii_case("login"))
        {
            return self.leave(scope, login, path, "type", "has no counterpart yet");
        }
        let mut text = |name: &str| {
            let text = self.positional(scope, &Kind::Text, login, name, path);
            text.unwrap_or_else(|| "\"\"".into())
        };
        let (user, password) = (text("user"), text("pass"));
        out.push_str(&format!("\n.credentials({user}, {password})"));
    }

    pub(super) fn smtp_service(
        &mut self,
        scope: &Scope,
        service: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let service = service.as_str().unwrap_or_default().to_lowercase();
        let known = MAIL_SERVICES.iter().find(|(name, ..)| *name == service);
        let Some((_, host, port)) = known else {
            let reason = "is a mail service that is not known, use `host` and `port`";
            return self.leave(scope, parent, path, "service", reason);
        };
        let is_missing = |name: &str| self.graph.get(parent, name).is_none();
        if is_missing("host") {
            out.push_str(&format!("\n.host({})", quote(host)));
        }
        if is_missing("port") {
            out.push_str(&format!("\n.port({port})"));
        }
    }

    pub(super) fn key_value(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let (adapter, options) = self.adapter(item);
        let store = match adapter.as_str() {
            "databaseKVAdapter" if options.is_null() => "database_kv()".into(),
            "redisKVAdapter" => match self.shape(scope, &REDIS_KV, options, path) {
                Some((store, _)) => store,
                None => "redis_kv()".into(),
            },
            _ => return self.leave(scope, parent, path, "kv", "has no counterpart yet"),
        };
        out.push_str(&format!("\n.kv({store})"));
    }

    pub(super) fn database(
        &mut self,
        scope: &Scope,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let (adapter, options) = self.adapter(item);
        let environment = match adapter.as_str() {
            "mongooseAdapter" => return self.mongodb(scope, options, path, out),
            "postgresAdapter" => "DATABASE_URL",
            "sqliteAdapter" => return self.sqlite(scope, options, path, out),
            "vercelPostgresAdapter" => "POSTGRES_URL",
            _ => return self.leave(scope, parent, path, "db", "has no counterpart yet"),
        };
        let pool = self.graph.get(options, "pool").unwrap_or(item);
        let url = match self.property(pool, "connectionString") {
            Some((file, _, expression)) => closure::address(self.project, file, expression),
            None => Some(closure::variable_or_empty(environment)),
        };
        let Some(url) = url else {
            let reason = "depends on environment variables";
            return self.leave(scope, pool, "db.pool", "connectionString", reason);
        };
        let mut database = format!("postgres({url})");
        self.setters(
            scope,
            POOL,
            pool,
            path,
            &["connectionString"],
            &mut database,
        );
        let skip = [
            "afterSchemaInit",
            "beforeSchemaInit",
            "generateSchemaOutputFile",
            "logger",
            "migrationDir",
            "pg",
            "pool",
            "prodMigrations",
            "query",
            "readReplicas",
        ];
        self.setters(scope, POSTGRES, options, path, &skip, &mut database);
        self.replicas(scope, options, path, &mut database);
        self.operator_handlers(scope, options, path, &mut database);
        self.leave_drizzle(scope, options, path);
        self.migrate(scope, options, path, &mut database);
        out.push_str(&format!("\n.db({database})"));
    }

    fn mongodb(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let url = self.positional(scope, &Kind::Text, options, "url", path);
        let url = url.unwrap_or_else(|| "\"\"".into());
        let mut database = format!("mongodb({url})");
        let skip = [
            "afterCreateConnection",
            "afterOpenConnection",
            "collectionsSchemaOptions",
            "migrationDir",
            "mongoMemoryServer",
            "prodMigrations",
            "transactionOptions",
            "url",
            "usePipelineInSortLookup",
        ];
        self.setters(scope, MONGODB, options, path, &skip, &mut database);
        let own = [
            "afterCreateConnection",
            "afterOpenConnection",
            "collectionsSchemaOptions",
        ];
        for name in own {
            if self
                .graph
                .get(options, name)
                .is_some_and(|own| !own.is_null())
            {
                let reason = "belongs to Mongoose, `client_options` changes the connection";
                self.leave(scope, options, path, name, reason);
            }
        }
        match self.graph.get(options, "transactionOptions") {
            Some(Value::Bool(false)) => database.push_str("\n.transactions(false)"),
            Some(own)
                if self
                    .graph
                    .object(own)
                    .is_some_and(|options| !options.is_empty()) =>
            {
                let reason = "is `transaction_options` now";
                self.leave(scope, options, path, "transactionOptions", reason);
            }
            _ => {}
        }
        self.migrate(scope, options, path, &mut database);
        out.push_str(&format!("\n.db({database})"));
    }

    pub(super) fn mongodb_client(
        &mut self,
        scope: &Scope,
        options: &'e Value,
        path: &str,
    ) -> Option<String> {
        let mut lines = String::new();
        for (name, _) in self.graph.object(options)? {
            let Some(prop) = MONGODB_CLIENT.iter().find(|prop| prop.key == name) else {
                let reason = "belongs into the address of the database";
                self.leave(scope, options, &join(path, name), name, reason);
                continue;
            };
            if matches!(prop.kind, Kind::Skip) {
                continue;
            }
            if let Some(value) = self.positional(scope, &prop.kind, options, name, path) {
                let value = match value.starts_with('"') {
                    true => format!("{value}.into()"),
                    false => value,
                };
                lines.push_str(&format!("options.{} = Some({value});\n", prop.setter));
            }
        }
        (!lines.is_empty()).then(|| format!("|options| {{\n{lines}}}"))
    }

    pub(super) fn collation(
        &mut self,
        scope: &Scope,
        options: &'e Value,
        path: &str,
    ) -> Option<String> {
        let mut out = String::from("Collation::builder()\n.locale(\"en\")");
        self.setters(scope, COLLATION, options, path, &["locale"], &mut out);
        Some(format!("{out}\n.build()"))
    }

    fn sqlite(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let client = self.graph.get(options, "client").unwrap_or(options);
        let url = self.positional(scope, &Kind::Text, client, "url", path);
        let url = url.unwrap_or_else(|| "\"\"".into());
        let has_token = self.graph.get(client, "authToken").is_some();
        if has_token || self.reads_property(client, "authToken") {
            let reason = "belongs to a remote server, which does not work yet";
            let path = join(path, "client.authToken");
            self.leave(scope, client, &path, "authToken", reason);
        }
        let mut database = format!("sqlite({url})");
        let skip = [
            "afterSchemaInit",
            "beforeSchemaInit",
            "client",
            "generateSchemaOutputFile",
            "logger",
            "migrationDir",
            "prodMigrations",
            "wal",
        ];
        self.setters(scope, SQLITE, options, path, &skip, &mut database);
        self.leave_drizzle(scope, options, path);
        self.migrate(scope, options, path, &mut database);
        out.push_str(&format!("\n.db({database})"));
    }

    fn leave_drizzle(&mut self, scope: &Scope, options: &'e Value, path: &str) {
        for (name, reason) in [
            ("afterSchemaInit", "changes tables, use `after_schema_init`"),
            (
                "beforeSchemaInit",
                "changes tables, use `after_schema_init`",
            ),
            ("logger", "is `LOG_LEVEL=trace` now"),
        ] {
            let is_empty = |value: &Value| {
                value.is_null()
                    || value == &Value::Bool(false)
                    || self.graph.array(value).is_some_and(<[Value]>::is_empty)
            };
            if self
                .graph
                .get(options, name)
                .is_some_and(|value| !is_empty(value))
            {
                self.leave(scope, options, path, name, reason);
            }
        }
    }

    fn replicas(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let name = "readReplicas";
        if self.graph.get(options, name).is_none_or(Value::is_null) {
            return;
        }
        let urls: Option<Vec<String>> = match self.property(options, name) {
            Some((file, _, expression)) => match expression.get_inner_expression() {
                Expression::ArrayExpression(urls) => urls
                    .elements
                    .iter()
                    .map(|url| closure::address(self.project, file, url.as_expression()?))
                    .collect(),
                _ => None,
            },
            None => None,
        };
        let Some(urls) = urls else {
            return self.leave(
                scope,
                options,
                path,
                name,
                "depends on environment variables",
            );
        };
        for url in urls {
            out.push_str(&format!("\n.read_replica({url})"));
        }
    }

    fn operator_handlers(
        &mut self,
        scope: &Scope,
        options: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let Some(query) = self.graph.get(options, "query") else {
            return;
        };
        let handlers = self.graph.get(query, "operatorHandlers");
        for handler in handlers
            .and_then(|list| self.graph.array(list))
            .into_iter()
            .flatten()
        {
            let call = match self.graph.item(handler) {
                Item::Node(_, node) => node.call.as_ref(),
                _ => None,
            };
            match call.map(|call| self.callee(call.site)).as_deref() {
                Some("postgresUnaccent") => {
                    out.push_str("\n.operator_handler(postgres_unaccent())")
                }
                _ => self.leave(scope, query, path, "operatorHandlers", "is written in SQL"),
            }
        }
    }

    fn migrate(&mut self, scope: &Scope, options: &'e Value, path: &str, out: &mut String) {
        let root = &self.project.root;
        let own = self.graph.text(options, "migrationDir");
        let production = self.graph.get(options, "prodMigrations");
        let Some(folder) = migrations::find(root, own) else {
            return;
        };
        let Ok(place) = folder.strip_prefix(root) else {
            return self.leave(
                scope,
                options,
                path,
                "migrationDir",
                "is outside of the app",
            );
        };
        let place = place.to_string_lossy();
        let module = module_path(self.project.within(&place));
        if !self.migrations.contains_key(&folder) {
            let list = match migrations::read(root, &folder) {
                Ok(list) => list,
                Err(error) => {
                    eprintln!("{error}");
                    return self.leave(scope, options, path, "migrationDir", "could not be read");
                }
            };
            let module = module.clone();
            self.migrations.insert(folder, Migrations { module, list });
        }
        let id = self.module(module.clone());
        let base = self.base.replace("::", "/").replacen("crate", "src", 1);
        out.push_str(&format!(
            "\n.migrations({})\n.migration_dir({})",
            reference(id, "all()"),
            quote(&format!("{base}/{}", module.join("/")))
        ));
        if production.is_some_and(|list| self.graph.array(list).is_some()) {
            out.push_str("\n.migrate_on_start(true)");
        }
    }
}
