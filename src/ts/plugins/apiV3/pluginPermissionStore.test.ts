import { describe, expect, it, vi } from 'vitest'
import {
    listPluginPermissions,
    permissionForage,
    permissionSessionCache,
    readSavedPluginGrants,
} from './pluginPermissionStore'

vi.mock('localforage', () => ({
    default: {
        createInstance: () => ({
            iterate: vi.fn(async (visit) => {
                visit(true, 'current_db')
                visit(true, 'old_dbWrite')
                visit(false, 'current_inlay')
                visit(Date.now(), 'Example_db_lastGrantTime')
            }),
            setItem: vi.fn(),
        }),
    },
}))

describe('plugin permission settings', () => {
    it('reads only saved grants for the installed script without caching or changing them', async () => {
        const grants = await readSavedPluginGrants()
        expect(grants).toEqual(new Set(['current_db', 'old_dbWrite']))
        expect(listPluginPermissions('current', grants)).toEqual([{ permission: 'db', status: 'allowed' }])
        expect(listPluginPermissions('unknown', grants)).toEqual([])
        expect(permissionSessionCache.get('current', 'db')).toBeUndefined()
        expect(permissionForage.setItem).not.toHaveBeenCalled()
    })

    it('shows session decisions even when an earlier grant remains on disk', () => {
        const grants = new Set(['session_db'])
        permissionSessionCache.set('session', 'db', false)
        permissionSessionCache.set('session', 'sendChat', true)
        expect(listPluginPermissions('session', grants)).toEqual([
            { permission: 'db', status: 'denied' },
            { permission: 'sendChat', status: 'allowed' },
        ])
    })
})
