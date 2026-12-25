import { useAuth, useConfig, useEntityVisibility, useTranslation } from '@payloadcms/ui'
import { getNavGroups } from '@payloadcms/ui/shared'

export const useNavGroups = () => {
  const { config } = useConfig()
  const { i18n } = useTranslation()
  const { permissions } = useAuth()
  const { visibleEntities } = useEntityVisibility()
  return getNavGroups(permissions!, visibleEntities, config as any, i18n)
}
