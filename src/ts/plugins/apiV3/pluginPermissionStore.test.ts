import { afterEach, describe, expect, it, vi } from 'vitest'
import { get } from 'svelte/store'
import {
    changePluginPermission,
    grantSaveWarning,
    listPluginPermissions,
    permissionSessionCache,
    readSavedPluginGrants,
    requestPluginPermission,
    unsavedPermissionChange,
} from './pluginPermissionStore'

const { store, setItem } = vi.hoisted(() => {
    const store = new Map<string, unknown>()
    return { store, setItem: vi.fn(async (key: string, value: unknown) => { store.set(key, value) }) }
})
vi.mock('localforage', () => ({
    default: {
        createInstance: () => ({
            iterate: async visit => store.forEach(visit),
            getItem: async key => store.get(key),
            removeItem: async key => store.delete(key),
            setItem,
        }),
    },
}))

const day = 86_400_000
afterEach(() => {
    store.clear()
    grantSaveWarning.set(null)
    setItem.mockClear()
    vi.useRealTimers()
})

describe('plugin permission grants', () => {
    it('keeps a failed approval in memory only until its original deadline', async () => {
        vi.useFakeTimers()
        const now = Date.now()
        setItem.mockRejectedValueOnce(new Error('Quota'))
        const prompt = vi.fn(async () => 'day' as const)
        const request = () => requestPluginPermission('Example', 'quota', 'db', prompt)
        expect(await request()).toBe(true)
        expect(get(grantSaveWarning)).toEqual({ name: 'Example', permission: 'db' })
        expect(unsavedPermissionChange('quota', 'db')).toBe('grant')
        vi.setSystemTime(now + day - 1)
        expect(await request()).toBe(true)
        expect(prompt).toHaveBeenCalledOnce()
        vi.setSystemTime(now + day)
        expect(await request()).toBe(true)
        expect(prompt).toHaveBeenCalledTimes(2)
        expect(unsavedPermissionChange('quota', 'db')).toBeUndefined()
    })

    it('limits an unsaved permanent approval to this page', async () => {
        setItem.mockRejectedValueOnce(new Error('Quota'))
        expect(await requestPluginPermission('Example', 'quota', 'dbWrite', async () => 'always')).toBe(true)
        expect(permissionSessionCache.get('quota', 'dbWrite')).toBe('reload')
    })

    it('reads legacy grants without mutating them or starting a fresh period', async () => {
        vi.useFakeTimers()
        const now = Date.now()
        store.set('legacy_db', true)
        store.set('Example_db_lastGrantTime', now - day)
        store.set('legacy_mainDom', true)
        store.set('legacy_provider', true)
        store.set('old_dbWrite', true)
        const grants = await readSavedPluginGrants()
        expect(listPluginPermissions('Example', 'legacy', grants)).toEqual([
            { permission: 'db', decision: now + 2 * day },
            { permission: 'mainDom', decision: 'always' },
            { permission: 'provider', decision: 0 },
        ])
        expect(permissionSessionCache.get('legacy', 'db')).toBeUndefined()
        const prompt = vi.fn(async () => false as const)
        const request = (permission: 'db' | 'mainDom' | 'provider') =>
            requestPluginPermission('Example', 'legacy', permission, prompt)
        expect(await request('db')).toBe(true)
        expect(await request('mainDom')).toBe(true)
        expect(prompt).not.toHaveBeenCalled()
        vi.setSystemTime(now + 2 * day)
        expect(await request('db')).toBe(false)
        expect(await request('provider')).toBe(false)
        expect(await request('mainDom')).toBe(true)
        expect(prompt).toHaveBeenCalledTimes(2)
        expect(store).toEqual(grants)
    })

    it('coalesces simultaneous requests and rechecks cached grants at expiry without a reload', async () => {
        vi.useFakeTimers()
        const now = Date.now()
        const prompt = vi.fn(async () => 'thirtyDays' as const)
        const request = () => requestPluginPermission('Name', 'timed', 'db', prompt)
        expect(await Promise.all([request(), request()])).toEqual([true, true])
        expect(store.get('v2:timed_db')).toBe(now + 30 * day)
        expect(store.has('timed_db')).toBe(false)
        vi.setSystemTime(now + 30 * day - 1)
        expect(await request()).toBe(true)
        expect(prompt).toHaveBeenCalledOnce()
        vi.setSystemTime(now + 30 * day)
        expect(await request()).toBe(true)
        expect(prompt).toHaveBeenCalledTimes(2)
    })

    it('keeps reload-only grants and denials in memory and isolates scripts', async () => {
        const prompt = vi.fn(async () => 'reload' as const)
        expect(await requestPluginPermission('Name', 'first', 'sendChat', prompt)).toBe(true)
        expect(await requestPluginPermission('Name', 'first', 'sendChat', prompt)).toBe(true)
        expect(await requestPluginPermission('Name', 'second', 'sendChat', async () => false)).toBe(false)
        expect(await requestPluginPermission('Name', 'second', 'sendChat', prompt)).toBe(false)
        expect(prompt).toHaveBeenCalledOnce()
        expect(store.size).toBe(0)
    })

    it('never extends an older script when a new script gets the same permission', async () => {
        store.set('older_db', true)
        store.set('Same_db_lastGrantTime', Date.now() - 4 * day)
        await requestPluginPermission('Same', 'newer', 'db', async () => 'always')
        expect(store.get('v2:newer_db')).toBe('always')
        const deny = vi.fn(async () => false as const)
        expect(await requestPluginPermission('Same', 'older', 'db', deny)).toBe(false)
        expect(deny).toHaveBeenCalledOnce()
    })

    it('reads saved decisions after reload and never falls back to an older permanent grant', async () => {
        store.set('v2:current_mainDom', Date.now() - 100)
        store.set('current_mainDom', true)
        store.set('v2:current_db', Date.now() + day)
        store.set('v2:current_provider', 'always')
        const deny = vi.fn(async () => false as const)
        expect(await requestPluginPermission('A', 'current', 'db', deny)).toBe(true)
        expect(await requestPluginPermission('A', 'current', 'provider', deny)).toBe(true)
        expect(await requestPluginPermission('A', 'current', 'mainDom', deny)).toBe(false)
        expect(deny).toHaveBeenCalledOnce()
        expect(listPluginPermissions('A', 'current', await readSavedPluginGrants())).toContainEqual({
            permission: 'mainDom', decision: false,
        })
    })
})

describe('permission changes in settings', () => {
    it('retires legacy permanent approvals when shortening a grant', async () => {
        store.set('short_mainDom', true)
        await changePluginPermission('short', 'mainDom', 'day')
        expect(store.has('short_mainDom')).toBe(false)
        expect(store.get('v2:short_mainDom')).toEqual(expect.any(Number))
    })

    it('blocks access immediately even if deleting the saved grant fails', async () => {
        permissionSessionCache.set('blocked', 'mainDom', 'always')
        const remove = vi.spyOn(store, 'delete').mockImplementationOnce(() => { throw new Error('Locked') })
        const save = changePluginPermission('blocked', 'mainDom', 'revoke')
        expect(permissionSessionCache.get('blocked', 'mainDom')).toBe(false)
        const request = () => requestPluginPermission('Example', 'blocked', 'mainDom', async () => 'always')
        const concurrent = request()
        await expect(save).rejects.toThrow('Locked')
        remove.mockRestore()
        expect(await concurrent).toBe(false)
        expect(await request()).toBe(false)
        expect(unsavedPermissionChange('blocked', 'mainDom')).toBe('revoke')
        await changePluginPermission('blocked', 'mainDom', 'revoke')
        expect(unsavedPermissionChange('blocked', 'mainDom')).toBeUndefined()
    })

    it('replaces the deadline from now, including for previously denied and expired grants', async () => {
        vi.useFakeTimers()
        const now = Date.now()
        const prompt = vi.fn(async () => false as const)
        permissionSessionCache.set('edit', 'db', false)
        await changePluginPermission('edit', 'db', 'week')
        expect(store.get('v2:edit_db')).toBe(now + 7 * day)
        expect(await requestPluginPermission('A', 'edit', 'db', prompt)).toBe(true)
        vi.setSystemTime(now + day)
        await changePluginPermission('edit', 'db', 'day')
        expect(permissionSessionCache.get('edit', 'db')).toBe(now + 2 * day)
        vi.setSystemTime(now + 2 * day)
        expect(await requestPluginPermission('A', 'edit', 'db', prompt)).toBe(false)
        await changePluginPermission('edit', 'db', 'always')
        expect(store.get('v2:edit_db')).toBe('always')
        expect(await requestPluginPermission('A', 'edit', 'db', prompt)).toBe(true)
        expect(prompt).toHaveBeenCalledOnce()
    })

    it.each(['revoke', 'reload'] as const)('clears both stored grants for %s without touching other permissions or scripts', async change => {
        store.set('edit_mainDom', true)
        store.set('v2:edit_mainDom', 'always')
        store.set('v2:other_mainDom', 'always')
        store.set('v2:edit_db', 'always')
        permissionSessionCache.set('edit', 'mainDom', 'always')
        const snapshot = await readSavedPluginGrants()
        const prompt = vi.fn()
        const save = changePluginPermission('edit', 'mainDom', change)
        const duringSave = requestPluginPermission('A', 'edit', 'mainDom', prompt)
        await save
        expect(await duringSave).toBe(change === 'reload')
        expect(await requestPluginPermission('A', 'edit', 'mainDom', prompt)).toBe(change === 'reload')
        expect(prompt).not.toHaveBeenCalled()
        expect(store).toEqual(new Map([['v2:other_mainDom', 'always'], ['v2:edit_db', 'always']]))
        expect(listPluginPermissions('A', 'edit', snapshot)).toContainEqual({
            permission: 'mainDom', decision: change === 'reload' ? 'reload' : false,
        })
    })

    it('blocks a request if revocation starts while saving the approval', async () => {
        let finish: () => void
        setItem.mockImplementationOnce((key, value) => new Promise<void>(resolve => {
            finish = () => {
                store.set(key, value)
                resolve()
            }
        }))
        const request = requestPluginPermission('A', 'writing', 'db', async () => 'always')
        await vi.waitFor(() => expect(setItem).toHaveBeenCalledOnce())
        const revoke = changePluginPermission('writing', 'db', 'revoke')
        finish()
        expect(await request).toBe(false)
        await revoke
        expect(store.size).toBe(0)
        expect(permissionSessionCache.get('writing', 'db')).toBe(false)
    })

    it('does not let an outstanding approval restore a revoked permission', async () => {
        let answer: (choice: 'always') => void
        const prompt = vi.fn(() => new Promise<'always'>(resolve => { answer = resolve }))
        const request = requestPluginPermission('A', 'pending', 'provider', prompt)
        await vi.waitFor(() => expect(prompt).toHaveBeenCalledOnce())
        const save = changePluginPermission('pending', 'provider', 'revoke')
        answer('always')
        await save
        expect(await request).toBe(false)
        expect(permissionSessionCache.get('pending', 'provider')).toBe(false)
        expect(store.size).toBe(0)
    })
})
