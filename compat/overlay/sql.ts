export const SQL_ROWS = `
  select c.relname as name, exists (
    select 1 from pg_attribute a where a.attrelid = c.oid and a.attname = 'id' and not a.attisdropped
  ) as sort
  from pg_class c
  where c.relkind = 'r' and c.relnamespace = 'public'::regnamespace and c.relname <> 'spatial_ref_sys'
  order by c.relname`

export const SQL_SCHEMA = {
  columns: `
    select table_name, column_name, udt_name, is_nullable, column_default, character_maximum_length,
      numeric_precision, datetime_precision
    from information_schema.columns
    where table_schema = 'public' and table_name not in ('spatial_ref_sys', 'geography_columns', 'geometry_columns')
    order by table_name, column_name`,
  constraints: `
    select conrelid::regclass::text as table, conname as name, pg_get_constraintdef(oid) as definition
    from pg_constraint
    where connamespace = 'public'::regnamespace and conrelid::regclass::text <> 'spatial_ref_sys'
    order by 1, 2`,
  enums: `
    select t.typname as name, array_agg(e.enumlabel::text order by e.enumsortorder) as values
    from pg_type t join pg_enum e on e.enumtypid = t.oid
    where t.typnamespace = 'public'::regnamespace
    group by t.typname order by 1`,
  indexes: `
    select tablename as table, indexname as name, indexdef as definition
    from pg_indexes
    where schemaname = 'public' and tablename <> 'spatial_ref_sys'
    order by 1, 2`,
}
