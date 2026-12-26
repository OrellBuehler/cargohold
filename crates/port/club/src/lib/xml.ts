const entities: Record<string, string> = {
  '"': '&quot;',
  '&': '&amp;',
  "'": '&apos;',
  '<': '&lt;',
  '>': '&gt;',
}

export const escapeXml = (text: string) => text.replace(/[<>&'"]/g, (letter) => entities[letter]!)

export const tag = (name: string, content?: null | string) =>
  content ? `<${name}>${escapeXml(content)}</${name}>` : ''
