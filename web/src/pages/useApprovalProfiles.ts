import { api, type QualityProfile } from '../api/client'
import { useApi } from '../api/useApi'
import { useUser } from '../lib/session'

/** The profiles an admin can approve with; none for others, who can't. */
export function useApprovalProfiles(): QualityProfile[] {
  const admin = useUser().role === 'admin'
  return useApi(admin ? 'quality-profiles' : null, api.qualityProfiles).data ?? []
}
