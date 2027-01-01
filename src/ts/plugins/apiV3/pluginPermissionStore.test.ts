import { afterEach, describe, expect, it, vi } from 'vitest'
import {
    listPluginPermissions,
    permissionSessionCache,
    readSavedPluginGrants,
    requestPluginPermission,
} from './pluginPermissionStore'

const store = vi.hoisted(() => new Map<string, unknown>())
vi.mock('localforage', () => ({
    default: {
        createInstance: () => ({
            iterate: async visit => store.forEach(visit),
            getItem: async key => store.get(key),
            setItem: async (key, value) => store.set(key, value),
        }),
    },
}))

const day = 86_400_000
afterEach(() => {
    store.clear()
    vi.useRealTimers()
})

describe('plugin permission grants', () => {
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
