import {
  sanitizeUrl,
  validateUrl,
} from '../../../../compat/.payload/packages/richtext-lexical/src/lexical/utils/url.ts'

let seed = 7
const random = (max: number) => (seed = (seed * 48271) % 2147483647) % max
const pick = (list: string[]) => list[random(list.length)]!

const known = [
  '/path/to/resource', '/', '#anchor', '/path#fragment', '/page?id=123#section', '/?global=true',
  'match', 'relative/path', '#', '/#', '/path/with spaces', '', 'http://', 'http:/example.com',
  'ftp://example .com', 'http://example', 'http//example.com', '://missing.scheme', 'https://',
  'mailto:email@example.com', 'tel:+1234567890', 'http://user:pass@example.com', 'www.example.com',
  'data:image/png;base64,AAAA=', 'data:image/svg+xml;base64,AAAA', 'javascript:alert(1)', 'a&b:c',
]
const schemes = ['', 'http:', 'https:', 'HTTPS:', 'ftp:', 'mailto:', 'tel:', 'ws:', 'file:', 'app+x:', '1a:', 'javascript:', 'data:']
const starts = ['', '//', '/', '///', '//', '//', '\\\\']
const users = ['', '', '', 'me@', 'me:secret@', 'a%20b@']
const hosts = [
  'example.com', 'www.example.com', 'example', 'sub.example.co.uk', '127.0.0.1', '1.2.3', '300.1.1.1',
  '[::1]', 'exa_mple.com', 'münchen.de', 'a..b', '.a.b', 'a.b.', 'exam%70le.com', 'a-b.com', 'x<y.com', '+123', '',
]
const ports = ['', '', '', ':80', ':99999', ':x', ':']
const paths = ['', '', '/', '/a/b', '/a.b', '/a~b', '/ä', '/a%20b', '/a+b', '/(x)', '/a b']
const queries = ['', '', '?', '?a=1&b=2', '?a[]=1', '?a=%20;c', '?a=/x', '??']
const fragments = ['', '', '#', '#top', '#top-bar', '#:~:text=x', '#a#b']

const urls = new Set(known)
while (urls.size < 600) {
  urls.add([schemes, starts, users, hosts, ports, paths, queries, fragments].map(pick).join(''))
}
const lines = [...urls].map((url) => JSON.stringify([url, validateUrl(url), sanitizeUrl(url), encodeURIComponent(url)]))
await Bun.write(new URL('urls.jsonl', import.meta.url), lines.join('\n') + '\n')
