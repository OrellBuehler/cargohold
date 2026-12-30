use std::{env, sync::LazyLock};

use cargohold::{
    Value,
    js::{Js, keys},
    json,
};

fn db_adapters() -> &'static Value {
    static DB_ADAPTERS: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "mongodb": {
                "envVar": "MONGODB_URL",
                "host": "localhost",
                "port": 27018,
                "label": "MongoDB",
                "profile": "mongodb",
                "source": "\n  import { mongooseAdapter } from '@payloadcms/db-mongodb'\n\n  \
                export const databaseAdapter = mongooseAdapter({\n    \n    ensureIndexes: \
                true,\n    url:\n        process.env.MONGODB_URL || process.env.DATABASE_URL \
                ||\n      'mongodb://payload:payload@localhost:27018/payload?authSource=admin&directConnection=true&replicaSet=rs0',\n\n  \
                })",
            },
            "mongodb-atlas": {
                "envVar": "MONGODB_ATLAS_URL",
                "host": "localhost",
                "port": 27019,
                "label": "MongoDB Atlas Local",
                "profile": "mongodb-atlas",
                "source": "\n  import { mongooseAdapter } from '@payloadcms/db-mongodb'\n\n  \
                export const databaseAdapter = mongooseAdapter({\n    ensureIndexes: \
                true,\n    url:\n        process.env.MONGODB_ATLAS_URL || process.env.DATABASE_URL \
                ||\n      'mongodb://localhost:27019/payload?directConnection=true&replicaSet=mongodb-atlas-local',\n  \
                })",
            },
            "cosmosdb": {
                "envVar": "MONGODB_URL",
                "host": "localhost",
                "port": 27018,
                "label": "MongoDB",
                "profile": "mongodb",
                "source": "\n  import { mongooseAdapter, compatibilityOptions } from '@payloadcms/db-mongodb'\n\n  \
                export const databaseAdapter = mongooseAdapter({\n    ...compatibilityOptions.cosmosdb,\n    \n    \
                ensureIndexes: true,\n    url:\n        process.env.MONGODB_URL \
                || process.env.DATABASE_URL ||\n      'mongodb://payload:payload@localhost:27018/payload?authSource=admin&directConnection=true&replicaSet=rs0',\n\n  \
                })",
            },
            "documentdb": {
                "envVar": "MONGODB_URL",
                "host": "localhost",
                "port": 27018,
                "label": "MongoDB",
                "profile": "mongodb",
                "source": "\n  import { mongooseAdapter, compatibilityOptions } from '@payloadcms/db-mongodb'\n\n  \
                export const databaseAdapter = mongooseAdapter({\n    ...compatibilityOptions.documentdb,\n    \n    \
                ensureIndexes: true,\n    url:\n        process.env.MONGODB_URL \
                || process.env.DATABASE_URL ||\n      'mongodb://payload:payload@localhost:27018/payload?authSource=admin&directConnection=true&replicaSet=rs0',\n\n  \
                })",
            },
            "firestore": {
                "envVar": "MONGODB_URL",
                "host": "localhost",
                "port": 27018,
                "label": "MongoDB",
                "profile": "mongodb",
                "source": "\n  import { mongooseAdapter, compatibilityOptions } from '@payloadcms/db-mongodb'\n\n  \
                export const databaseAdapter = mongooseAdapter({\n    ...compatibilityOptions.firestore,\n    \n    \
                ensureIndexes: true,\n    url:\n        process.env.MONGODB_URL \
                || process.env.DATABASE_URL ||\n      'mongodb://payload:payload@localhost:27018/payload?authSource=admin&directConnection=true&replicaSet=rs0',\n\n    \
                // The following options prevent some tests from failing.\n    \
                // More work needed to get tests succeeding without these options.\n    \
                ensureIndexes: true,\n    disableIndexHints: false,\n    useAlternativeDropDatabase: \
                false,\n  })",
            },
            "postgres": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n  import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    pool: {\n      \
                connectionString: process.env.POSTGRES_URL || process.env.DATABASE_URL \
                || 'postgres://payload:payload@localhost:5433/payload',\n    },\n  \
                })",
            },
            "postgres-custom-schema": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n  import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    pool: {\n      \
                connectionString: process.env.POSTGRES_URL || process.env.DATABASE_URL \
                || 'postgres://payload:payload@localhost:5433/payload',\n    },\n    \
                schemaName: 'custom',\n  })",
            },
            "postgres-uuid": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n    import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    idType: \
                'uuid',\n    pool: {\n      connectionString: process.env.POSTGRES_URL \
                || process.env.DATABASE_URL || 'postgres://payload:payload@localhost:5433/payload',\n    \
                },\n  })",
            },
            "postgres-uuidv7": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n    import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    idType: \
                'uuidv7',\n    pool: {\n      connectionString: process.env.POSTGRES_URL \
                || process.env.DATABASE_URL || 'postgres://payload:payload@localhost:5433/payload',\n    \
                },\n  })",
            },
            "postgres-read-replica": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n  import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    pool: {\n      \
                connectionString: process.env.POSTGRES_URL || process.env.DATABASE_URL \
                || 'postgres://payload:payload@localhost:5433/payload',\n    },\n    \
                readReplicas: [\n      process.env.POSTGRES_REPLICA_URL || 'postgres://payload:payload@localhost:5434/payload',\n    \
                ],\n  })",
            },
            "postgres-read-replicas": {
                "envVar": "POSTGRES_URL",
                "host": "localhost",
                "port": 5433,
                "label": "PostgreSQL",
                "profile": "postgres",
                "source": "\n  import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    pool: {\n      \
                connectionString: process.env.POSTGRES_URL || process.env.DATABASE_URL \
                || 'postgres://payload:payload@localhost:5433/payload',\n    },\n    \
                readReplicas: [\n      process.env.POSTGRES_REPLICA_URL || 'postgres://payload:payload@localhost:5434/payload',\n    \
                ],\n  })",
            },
            "content-api": {
                "envVar": "CONTENT_API_URL",
                "source": "\nimport { contentAPIAdapter } from '@payloadcms/figma'\nexport \
                const databaseAdapter = contentAPIAdapter({\n  auth: {\n    mode: \
                'devJwt',\n  },\n  url: process.env.CONTENT_API_URL || 'http://localhost:8080',\n  \
                contentSystemId: process.env.CONTENT_SYSTEM_ID || '00000000-0000-4000-8000-000000000001',\n\
                })\n  ",
            },
            "vercel-postgres-read-replica": {
                "envVar": "POSTGRES_URL",
                "source": "\n  import { vercelPostgresAdapter } from '@payloadcms/db-vercel-postgres'\n\n  \
                export const databaseAdapter = vercelPostgresAdapter({\n    pool: \
                {\n      connectionString: process.env.POSTGRES_URL || process.env.DATABASE_URL,\n    \
                },\n    readReplicas: [process.env.POSTGRES_REPLICA_URL],\n  })\n  ",
            },
            "sqlite": {
                "envVar": "SQLITE_URL",
                "source": "\n  import { sqliteAdapter } from '@payloadcms/db-sqlite'\n\n  export \
                const databaseAdapter = sqliteAdapter({\n    client: {\n      url: \
                process.env.SQLITE_URL || process.env.DATABASE_URL || 'file:./payload.db',\n    \
                },\n    autoIncrement: true\n  })",
            },
            "sqlite-uuid": {
                "envVar": "SQLITE_URL",
                "source": "\n  import { sqliteAdapter } from '@payloadcms/db-sqlite'\n\n  export \
                const databaseAdapter = sqliteAdapter({\n    idType: 'uuid',\n    \
                client: {\n      url: process.env.SQLITE_URL || process.env.DATABASE_URL \
                || 'file:./payload.db',\n    }\n  })",
            },
            "sqlite-uuidv7": {
                "envVar": "SQLITE_URL",
                "source": "\n  import { sqliteAdapter } from '@payloadcms/db-sqlite'\n\n  export \
                const databaseAdapter = sqliteAdapter({\n    idType: 'uuidv7',\n    \
                client: {\n      url: process.env.SQLITE_URL || process.env.DATABASE_URL \
                || 'file:./payload.db',\n    }\n  })",
            },
            "supabase": {
                "envVar": "POSTGRES_URL",
                "source": "\n  import { postgresAdapter } from '@payloadcms/db-postgres'\n\n  \
                export const databaseAdapter = postgresAdapter({\n    pool: {\n      \
                connectionString:\n        process.env.POSTGRES_URL || process.env.DATABASE_URL \
                || 'postgresql://postgres:postgres@127.0.0.1:54322/postgres',\n    \
                },\n  })",
            },
            "d1": {
                "source": "\nimport { sqliteD1Adapter } from '@payloadcms/db-d1-sqlite'\n\n\
                export const databaseAdapter = sqliteD1Adapter({ binding: global.d1, \
                autoIncrement: true })\n  ",
            },
        })
    });
    &DB_ADAPTERS
}

pub fn get_current_database_adapter() -> Option<Value> {
    let db_adapter = env::var("PAYLOAD_DATABASE").ok();
    if db_adapter.is_truthy() && keys(db_adapters()).includes(&db_adapter) {
        return db_adapter.to_json();
    }
    Some(Value::from("mongodb"))
}
