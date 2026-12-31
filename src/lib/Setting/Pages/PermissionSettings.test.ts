import { afterEach, describe, expect, it, vi } from 'vitest'
import { mount, tick, unmount } from 'svelte'
import { language } from 'src/lang'
import { permissionSessionCache } from 'src/ts/plugins/apiV3/pluginPermissionStore'
import PermissionSettings from './PermissionSettings.svelte'

const { plugins, iterate, hasher } = vi.hoisted(() => ({
    plugins: [] as { name: string, version: string, script: string, displayName?: string }[],
    iterate: vi.fn(),
    hasher: vi.fn(async (bytes: Uint8Array) => new TextDecoder().decode(bytes)),
}))

vi.mock('src/ts/stores.svelte', () => ({ DBState: { db: { plugins } } }))
vi.mock('src/ts/parser/parser.svelte', () => ({ hasher }))
vi.mock('localforage', () => ({ default: { createInstance: () => ({ iterate }) } }))

const labels = language.pluginPermissions
const target = document.createElement('div')
let page: ReturnType<typeof mount>

afterEach(async () => {
    await unmount(page)
    plugins.length = 0
    vi.clearAllMocks()
})

describe('permission settings', () => {
    it('skips storage and hashing when there are no v3 plugins', async () => {
        plugins.push({ name: 'Legacy', version: '2.1', script: 'old' })
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.textContent).toContain(labels.empty))
        expect(hasher).not.toHaveBeenCalled()
        expect(iterate).not.toHaveBeenCalled()
    })

    it('shows the first decision while the page is open', async () => {
        plugins.push({ name: 'New plugin', version: '3.0', script: 'new' })
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.textContent).toContain(labels.empty))
        permissionSessionCache.set('new', 'sendChat', false)
        await tick()
        expect(target.textContent).toContain(labels.names.sendChat)
        expect(target.textContent).toContain(labels.denied)
        expect(target.textContent).not.toContain(labels.empty)
    })

    it('updates the expanded list on a session decision without reading storage again', async () => {
        plugins.push({ name: 'Example', displayName: 'Example Plugin', version: '3.0', script: 'current' })
        iterate.mockImplementationOnce(async visit => {
            visit(true, 'previous_dbWrite')
            visit(true, 'current_db')
        })
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.textContent).toContain(labels.saved))
        const details = target.querySelector('details')!
        details.open = true
        expect(details.textContent).toContain('Example Plugin')
        expect(details.textContent).toContain(language.disabled)
        expect(details.textContent).toContain(labels.names.db)
        expect(details.textContent).not.toContain(labels.names.dbWrite)

        permissionSessionCache.set('current', 'db', false)
        permissionSessionCache.set('current', 'mainDom', true)
        await tick()
        expect(target.querySelector('details')?.open).toBe(true)
        expect(details.textContent).toContain(labels.denied)
        expect(details.textContent).toContain(labels.allowed)
        expect(details.textContent).not.toContain(labels.saved)
        expect(iterate).toHaveBeenCalledOnce()
        expect(hasher).toHaveBeenCalledOnce()
    })

    it('distinguishes a storage failure from an empty list', async () => {
        plugins.push({ name: 'Example', version: '3.0', script: 'example' })
        iterate.mockRejectedValueOnce(new Error('Storage unavailable'))
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('[role="alert"]')?.textContent).toBe(labels.error))
        expect(target.textContent).not.toContain(labels.empty)
    })
})
