// A number is the absolute expiry time in milliseconds. Only timed and
// permanent grants are persisted. A denial lasts until the page reloads.
export type PluginPermissionDecision = false | 'reload' | 'always' | number

export const permissionDurations = ['reload', 'day', 'threeDays', 'week', 'thirtyDays', 'threeMonths', 'always'] as const
export type PermissionDuration = typeof permissionDurations[number]

const day = 24 * 60 * 60 * 1000
const days = { day: 1, threeDays: 3, week: 7, thirtyDays: 30 }

export function grantUntil(duration: PermissionDuration, now: number) {
    if (duration === 'reload' || duration === 'always') return duration
    if (duration === 'threeMonths') {
        // Preserve local time and clamp the day to the end of the target month.
        const date = new Date(now)
        const originalDay = date.getDate()
        date.setMonth(date.getMonth() + 4, 0)
        date.setDate(Math.min(originalDay, date.getDate()))
        return date.getTime()
    }
    return now + days[duration] * day
}

export function isActiveGrant(decision: PluginPermissionDecision | undefined, now = Date.now()) {
    return decision === 'reload' || decision === 'always' || (typeof decision === 'number' && decision > now)
}
