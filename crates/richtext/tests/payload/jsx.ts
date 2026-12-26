import { collectTopLevelJSXInLines } from '../../../../compat/.payload/packages/richtext-lexical/src/utilities/jsx/collectTopLevelJSXInLines.ts'
import {
  extractFrontmatter,
  extractPropsFromJSXPropsString,
  frontmatterToObject,
  objectToFrontmatter,
  propsToJSXString,
} from '../../../../compat/.payload/packages/richtext-lexical/src/index.ts'

const attempt = (run: () => any) => {
  try {
    return run() ?? null
  } catch {
    return null
  }
}

const props = [
  '',
  '  ',
  'key="value"',
  "key='value'",
  'key={[1, 2, 3, [1, 2]]}',
  'object={4}',
  'object={-4.5} other={1e3}',
  'object={{"test": 1}}',
  'key="value" object={{key: "value"}}',
  'global packageId="myId" uniqueId="some unique id!" update',
  'global key="value" object={{hello: 1, key: "value", nested: { key: "value" }, something: "test", test: [1, 2, 3]}} packageId="myId" update',
  'key={[1, 2, { hello: "there" }]}',
  'key={[1, 2, { hello: `there` }]}',
  'key={[1, 2, { hello: `Hello\nthere` }]}',
  'a={true} b={false} c={null} d={undefined}',
  'a={"text"} b={`text`}',
  "a={'text'}",
  'a="it\'s" b=\'say "x"\'',
  'a={{ b: [ { c: { d: [] } } ] }}\n  e',
  'a={{b: 1,}}',
  'a={[1,]}',
  'a={}',
  'a={{}} b={[]}',
  'a="&quot;x&quot;"',
  'data-id="4" aria.label="x"',
  'a = "b"',
  'a={"\\u00e4\\n"}',
]
const values = [
  { a: 'say "x"', b: "it's", c: 1.5, d: true, e: false, f: null, g: '' },
  { a: [1, 'x', { b: null }], c: { d: "it's", e: { f: [true] } }, g: [] },
]
const texts = [
  '---\ntitle: One\ntags: [a, "b", \'c\']\n---\n\n# Hello\n\nText',
  '---\ntitle: "One: two"\ndraft: true\norder: 3\n---\nText',
  '---\ntitle: One\n---',
  '---\nb: 1\n10: ten\n01: text\n2: two\n---\nText',
  '# No frontmatter\n---\na: b\n---',
  '---\n\nempty: \n key: x \n---\n\nText\n',
  '',
  '---\na\n---\nb',
]
const tags = [
  ['One', '<One a="b">\ntext\n</One>'],
  ['One', '<One />\n<One b={1}/>\n<Two>\n<One>x</One>\n</Two>'],
  ['One', 'a\n<One>\n<One>\nx\n</One>\n</One>\nb'],
  ['One', '<One\n  a="b"\n  c={{d: 1}}\n>\n  text\n\n  more\n</One>'],
  ['One', 'none'],
]
const lines = [
  ...props.map((text) => {
    const own = attempt(() => extractPropsFromJSXPropsString({ propsString: text }))
    return ['props', text, own, own && attempt(() => propsToJSXString({ props: own }))]
  }),
  ...values.map((own) => ['values', own, propsToJSXString({ props: own })]),
  ...texts.map((text) => {
    const parts = extractFrontmatter(text)
    const object = frontmatterToObject(parts.frontmatter)
    return ['frontmatter', text, parts, object, attempt(() => objectToFrontmatter(object))]
  }),
  ...tags.map(([name, text]) => [
    'tags',
    name,
    text,
    attempt(() => collectTopLevelJSXInLines(text!.split('\n'), name!)),
  ]),
]
await Bun.write('jsx.jsonl', lines.map((line) => JSON.stringify(line)).join('\n') + '\n')
process.exit()
