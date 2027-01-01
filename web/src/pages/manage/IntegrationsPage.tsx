import { api } from '../../api/client'
import { useApi } from '../../api/useApi'
import { ApiKeys } from './ApiKeys'
import { ArrSetup } from './ArrSetup'
import { Plugins } from './Plugins'
import { ManageFrame, SubTabs } from './ui'
import { Webhooks } from './Webhooks'

/** Connections to other tools. */
export function IntegrationsPage({ tab }: { tab: 'apps' | 'keys' | 'webhooks' }) {
  const keys = useApi('api-keys', api.apiKeys)
  const hooks = useApi('webhooks', api.webhooks)
  const failing = hooks.data?.some((w) => w.enabled && w.failures > 0)
  return (
    <ManageFrame title="Integrations">
      <SubTabs
        label="Integrations"
        current={tab}
        tabs={[
          { id: 'apps', label: 'Apps & plugins', to: '/manage/integrations' },
          { id: 'keys', label: 'API keys', to: '/manage/integrations/keys' },
          {
            id: 'webhooks',
            label: 'Webhooks',
            to: '/manage/integrations/webhooks',
            alert: failing ? 'A webhook is failing' : undefined,
          },
        ]}
      />
      {tab === 'apps' && (
        <>
          <ArrSetup keys={keys} />
          <Plugins />
        </>
      )}
      {tab === 'keys' && <ApiKeys keys={keys} />}
      {tab === 'webhooks' && <Webhooks hooks={hooks} />}
    </ManageFrame>
  )
}
