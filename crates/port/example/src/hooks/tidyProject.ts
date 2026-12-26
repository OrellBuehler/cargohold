import type { CollectionBeforeChangeHook } from 'payload'

const nameOf = (step) => `${step.title} (${step.hours})`

export const tidyProject: CollectionBeforeChangeHook = ({ data }) => {
  const { draftNotes, ...project } = data
  project.labels = project.labels
    ?.map((label) => label.trim().toLowerCase())
    .filter((label, index, all) => all.indexOf(label) === index)
  const seen = new Set()
  project.links = (project.links || []).filter((link) => {
    if (seen.has(link.url)) {
      return false
    }
    seen.add(link.url)
    return true
  })
  project.steps?.forEach((step, index) => {
    step.position = index + 1
    step.cost = step.hours * (project.rate || 100)
  })
  for (const link of project.links || []) {
    link.checked = true
  }
  project.summary = (project.steps || []).map(nameOf).join(', ')
  project.lastStep = project.steps?.at(-1)?.title
  project.mainStep = (project.steps || []).findIndex((step) => step.isMain)
  project.code = Buffer.from(String(project.title)).toString('base64url')
  return project
}
