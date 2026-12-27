import { get } from 'svelte/store'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const disk = vi.hoisted(() => new Map<string, unknown>())

vi.mock('localforage', () => ({
    default: {
        createInstance: () => ({
            getItem: async (key: string) => disk.get(key) ?? null,
            setItem: async (key: string, value: unknown) => void disk.set(key, value),
            removeItem: async (key: string) => void disk.delete(key),
        }),
    },
}))

vi.mock('src/ts/stores.svelte', async () => {
    const { writable } = await import('svelte/store')
    return { alertStore: writable({ type: 'none', msg: 'n' }), DBState: { db: {} }, selIdState: { selId: -1 } }
})

import { alertConfirm } from 'src/ts/alert'
import { alertStore } from 'src/ts/stores.svelte'
import { isPermissionPromptOpen, permissionPromptStore, promptForPermission } from './prompt'
import { devicePermissionStore } from './store'
import { systemPermissions } from './system'

const plugin = { kind: 'plugin', id: 'script-hash', name: 'Demo' }

beforeEach(() => disk.clear())
afterEach(() => vi.unstubAllGlobals())

describe('promptForPermission', () => {
    it('is not answered by an alert that opens at the same time', async () => {
        const granted = promptForPermission('Plugin Demo wants your database')
        const alert = alertConfirm('Do you like cats?')

        alertStore.set({ type: 'none', msg: 'yes' })
        expect(await alert).toBe(true)
        expect(get(permissionPromptStore).message).toBe('Plugin Demo wants your database')

        get(permissionPromptStore).answer(false)
        expect(await granted).toBe(false)
        expect(isPermissionPromptOpen()).toBe(false)
    })

    it('ignores a late answer from a prompt that is already closed', async () => {
        const first = promptForPermission('first')
        const { answer } = get(permissionPromptStore)
        answer(true)
        await first

        const second = promptForPermission('second')
        answer(false)
        expect(get(permissionPromptStore).message).toBe('second')
        get(permissionPromptStore).answer(true)
        expect(await second).toBe(true)
    })
})

describe('devicePermissionStore', () => {
    it('reads grants stored by earlier versions', async () => {
        disk.set('script-hash_db', true)
        disk.set('Demo_db_lastGrantTime', 1234)
        disk.set('script-hash_mainDom', true)

        expect(await devicePermissionStore.grantedAt(plugin, 'db')).toBe(1234)
        expect(await devicePermissionStore.grantedAt(plugin, 'mainDom')).toBe(0)
        expect(await devicePermissionStore.grantedAt({ ...plugin, id: 'changed' }, 'db')).toBeUndefined()
    })

    it('stores plugin grants in the format of earlier versions and forgets them completely', async () => {
        await devicePermissionStore.grant(plugin, 'db', 1234)
        expect(Object.fromEntries(disk)).toEqual({ 'script-hash_db': true, Demo_db_lastGrantTime: 1234 })

        await devicePermissionStore.forget(plugin, 'db')
        expect(disk.size).toBe(0)
    })

    it('keeps other kinds of subjects apart from plugins', async () => {
        await devicePermissionStore.grant({ ...plugin, kind: 'mcp' }, 'db', 1234)

        expect(await devicePermissionStore.grantedAt(plugin, 'db')).toBeUndefined()
    })
})

describe('systemPermissions', () => {
    const stubNotification = (permission: string, answer = permission) => {
        const requestPermission = vi.fn(async () => answer)
        vi.stubGlobal('Notification', { permission, requestPermission })
        return requestPermission
    }

    it('asks for notifications while they are undecided', async () => {
        const requestPermission = stubNotification('default', 'granted')

        expect(await systemPermissions.status('notifications')).toBe('notDetermined')
        expect(await systemPermissions.request('notifications')).toBe(true)
        expect(requestPermission).toHaveBeenCalledOnce()
    })

    it.each([
        ['granted', true],
        ['denied', false],
    ])('does not ask for notifications that are already %s', async (permission, expected) => {
        const requestPermission = stubNotification(permission)

        expect(await systemPermissions.request('notifications')).toBe(expected)
        expect(requestPermission).not.toHaveBeenCalled()
    })

    it('treats a dismissed notification prompt as not granted', async () => {
        stubNotification('default', 'default')

        expect(await systemPermissions.request('notifications')).toBe(false)
    })

    it('is restricted where the browser has no such feature', async () => {
        vi.stubGlobal('Notification', undefined)
        vi.stubGlobal('navigator', {})

        expect(await systemPermissions.status('notifications')).toBe('restricted')
        expect(await systemPermissions.request('notifications')).toBe(false)
        expect(await systemPermissions.request('persistentStorage')).toBe(false)
    })

    it('does not ask for persistent storage that is already granted', async () => {
        const persist = vi.fn(async () => true)
        const storage = { persist, persisted: async () => true }
        vi.stubGlobal('navigator', { storage })
        expect(await systemPermissions.request('persistentStorage')).toBe(true)
        expect(persist).not.toHaveBeenCalled()

        storage.persisted = async () => false
        expect(await systemPermissions.request('persistentStorage')).toBe(true)
        expect(persist).toHaveBeenCalledOnce()
    })
})
