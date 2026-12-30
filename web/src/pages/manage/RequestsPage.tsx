import { REQUEST_RULES_TODO } from '../../lib/reports'
import { useQueryParam } from '../../lib/router'
import { AskButton, RequestList } from '../RequestList'
import { ManageFrame, PlaceholderNotice, SectionCard, SubTabs } from './ui'
import ui from './ui.module.css'

const PATH = '/manage/requests'

/** TODO: load and save these once request rules are built. */
function Rules() {
  return (
    <SectionCard
      id="edit-request-rules"
      title="Request rules"
      description="You can override these for one person under Users & sign-in."
      footer={
        <button
          type="button"
          className={`${ui.button} ${ui.primary}`}
          disabled
          title={REQUEST_RULES_TODO}
        >
          Save
        </button>
      }
    >
      <label className={ui.field}>
        Who can request
        <select className={ui.select} disabled title={REQUEST_RULES_TODO}>
          <option>Everyone except guests</option>
        </select>
      </label>
      <label className={ui.field}>
        Approved without asking
        <select className={ui.select} disabled title={REQUEST_RULES_TODO}>
          <option>Admins</option>
        </select>
      </label>
      <label className={ui.field}>
        Limit per user per week
        <input
          type="number"
          className={ui.input}
          placeholder="No limit"
          disabled
          title={REQUEST_RULES_TODO}
        />
      </label>
      <label className={ui.check} title={REQUEST_RULES_TODO}>
        <input type="checkbox" checked disabled readOnly />
        <span>
          Declining asks for a reason
          <span className={ui.muted}>The requester sees it.</span>
        </span>
      </label>
    </SectionCard>
  )
}

/** The same requests as on the Requests page, and the rules for them. */
export function RequestsPage() {
  const tab = useQueryParam('tab') === 'rules' ? 'rules' : 'requests'
  return (
    <ManageFrame
      title="Requests"
      subtitle="Approving adds it to Wanted in the library you pick, where Sonarr and Radarr pick it up."
      actions={<AskButton />}
    >
      <SubTabs
        label="Requests"
        current={tab}
        tabs={[
          { id: 'requests', label: 'Requests', to: PATH },
          { id: 'rules', label: 'Rules', to: `${PATH}?tab=rules` },
        ]}
      />
      {tab === 'requests' && <RequestList path={PATH} />}
      {tab === 'rules' && (
        <>
          <PlaceholderNotice>
            Rules aren’t built yet. For now everyone but guests can ask, and an admin decides on
            every request.
          </PlaceholderNotice>
          <Rules />
        </>
      )}
    </ManageFrame>
  )
}
