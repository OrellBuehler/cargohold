import type { Field, GroupField } from 'payload'

export type LinkAppearances = 'default' | 'outline'

const appearanceOptions: Record<LinkAppearances, { label: string; value: string }> = {
  default: { label: 'Default', value: 'default' },
  outline: { label: 'Outline', value: 'outline' },
}

export const link = ({
  appearances,
  disableLabel = false,
  overrides = {},
}: {
  appearances?: LinkAppearances[] | false
  disableLabel?: boolean
  overrides?: Partial<GroupField>
} = {}): Field => {
  const fields: Field[] = [
    { name: 'type', type: 'radio', defaultValue: 'reference', options: ['reference', 'custom'] },
    {
      name: 'url',
      type: 'text',
      required: true,
      admin: { condition: (_, siblingData) => siblingData?.type === 'custom' },
      validate: (value: unknown) => {
        if (!value) return 'Required'
        try {
          new URL(String(value))
          return true
        } catch {
          return 'Not an address'
        }
      },
    },
  ]
  if (!disableLabel) fields.push({ name: 'label', type: 'text', required: true })
  if (appearances !== false) {
    fields.push({
      name: 'appearance',
      type: 'select',
      defaultValue: 'default',
      options: (appearances ?? ['default', 'outline']).map((name) => appearanceOptions[name]),
    })
  }
  return { name: 'link', type: 'group', fields, ...overrides } as Field
}
