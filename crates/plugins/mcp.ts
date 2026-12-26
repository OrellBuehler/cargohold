Bun.plugin({
  name: 'without cloudflare',
  setup: ({ onLoad }) =>
    onLoad({ filter: /cloudflareWorkers\/index\.ts$/ }, () => ({
      contents: 'export const registerCloudflareWorkersShim = () => {}',
      loader: 'ts',
    })),
})

export async function mcpTools(payloadDir: string): Promise<object> {
  const source = `${payloadDir}/packages/plugin-mcp/src/mcp`
  const { COLLECTION_AUTH_BUILTINS, COLLECTION_BUILTINS, GLOBAL_BUILTINS, TOOL_BUILTINS } = await import(
    `${source}/builtinTools.ts`
  )
  const { sanitizeMCPConfig } = await import(`${source}/sanitizeMCPConfig.ts`)
  const { buildMcpServer } = await import(`${source}/buildMcpServer.ts`)
  const { createMcpHandler } = await import(Bun.resolveSync('@modelcontextprotocol/server', source))

  const authTools = Object.fromEntries(Object.keys(COLLECTION_AUTH_BUILTINS).map((key) => [key, true]))
  const collection = { slug: 'all', auth: true, disableDuplicate: false, upload: true, versions: true }
  const config = { collections: [collection], globals: [{ slug: 'all', versions: true }] }
  const pluginConfig = sanitizeMCPConfig({ config, pluginConfig: { collections: { all: { tools: authTools } } } })

  const logger = { debug() {}, info() {}, warn() {} }
  const plugins = [{ slug: '@payloadcms/plugin-mcp', sanitizedOptions: pluginConfig }]
  const req = { payload: { config: { plugins }, logger: { child: () => logger } } }
  const authorizedMCP = { items: pluginConfig.items, overrideAccess: true }
  const handler = createMcpHandler(() => buildMcpServer({ authorizedMCP, pluginConfig, req }))
  const response = await handler.fetch(
    new Request('http://localhost/mcp', {
      body: JSON.stringify({ id: 1, jsonrpc: '2.0', method: 'tools/list' }),
      headers: { accept: 'application/json, text/event-stream', 'content-type': 'application/json' },
      method: 'POST',
    }),
  )
  const text = await response.text()
  const listed: any[] = JSON.parse(text.slice(text.indexOf('{'))).result.tools

  const describe = (builtins: Record<string, any>) =>
    Object.entries(builtins).map(([key, { mcpName, tool: _, ...needs }]) => {
      const { name, ...tool } = listed.find(({ name }) => name === mcpName)
      return { key, name, ...needs, ...tool }
    })
  return {
    collection: describe(COLLECTION_BUILTINS),
    auth: describe(COLLECTION_AUTH_BUILTINS),
    global: describe(GLOBAL_BUILTINS),
    top: describe(TOOL_BUILTINS),
  }
}
