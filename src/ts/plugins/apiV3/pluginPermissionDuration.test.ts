import { describe, expect, it } from 'vitest'
import { grantUntil, isActiveGrant } from './pluginPermissionDuration'

describe('permission duration', () => {
    it.each([
        ['day', 1], ['threeDays', 3], ['week', 7], ['thirtyDays', 30],
    ] as const)('expires %s after exactly %i days', (duration, days) => {
        const now = Date.now()
        const grant = grantUntil(duration, now)
        const end = now + days * 86_400_000
        expect(grant).toBe(end)
        expect(isActiveGrant(grant, end - 1)).toBe(true)
        expect(isActiveGrant(grant, end)).toBe(false)
    })

    it.each([
        [new Date(2027, 0, 31, 17, 30), new Date(2027, 3, 30, 17, 30)],
        [new Date(2027, 10, 30, 11), new Date(2028, 1, 29, 11)],
        [new Date(2027, 11, 12, 10), new Date(2028, 2, 12, 10)],
    ])('adds three calendar months to %s, clamping to month end', (start, end) => {
        expect(grantUntil('threeMonths', start.getTime())).toBe(end.getTime())
    })

    it('distinguishes reload-only and permanent grants from a denial or no decision', () => {
        expect(grantUntil('reload', 0)).toBe('reload')
        expect(grantUntil('always', 0)).toBe('always')
        expect(isActiveGrant('reload')).toBe(true)
        expect(isActiveGrant('always')).toBe(true)
        expect(isActiveGrant(false)).toBe(false)
        expect(isActiveGrant(undefined)).toBe(false)
    })
})
