type Call = (method: 'execute' | 'executeScript', args: unknown) => Promise<any>
type Statement = [string, unknown[]] | string | { args?: unknown; sql: string }

const resultSet = (documents: Record<string, unknown>[]) => {
  const columns = Object.keys(documents[0] ?? {})
  return {
    columns,
    columnTypes: columns.map(() => ''),
    lastInsertRowid: undefined,
    rows: documents.map((document) => {
      const values = Object.values(document)
      const row = Object.defineProperty({ ...document }, 'length', { value: values.length })
      values.forEach((value, index) => Object.defineProperty(row, index, { value }))
      return row
    }),
    rowsAffected: 0,
  }
}

export const sqliteClient = (call: Call) => {
  const execute = async (statement: Statement, more?: unknown) => {
    const [sql, args = []] =
      typeof statement === 'string'
        ? [statement, more]
        : Array.isArray(statement)
          ? statement
          : [statement.sql, statement.args]
    if (!Array.isArray(args)) {
      throw new Error('Named SQL parameters are not available when testing Cargohold')
    }
    return resultSet(await call('execute', { params: args, statement: sql }))
  }

  return {
    batch: async (statements: Statement[]) => {
      const results = []
      for (const statement of statements) {
        results.push(await execute(statement))
      }
      return results
    },
    close: () => {},
    execute,
    executeMultiple: (sql: string) => call('executeScript', { sql }),
    transaction: () => {
      throw new Error('SQL transactions are not available when testing Cargohold on SQLite')
    },
  }
}
