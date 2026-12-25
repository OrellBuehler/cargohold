import type { ReactNode } from 'react'

const baseClass = 'template-minimal'

export const MinimalTemplate = ({
  children,
  className,
}: {
  children?: ReactNode
  className?: string
}) => (
  <section className={[className, baseClass, `${baseClass}--width-normal`].filter(Boolean).join(' ')}>
    <div className={`${baseClass}__wrap`}>{children}</div>
  </section>
)
