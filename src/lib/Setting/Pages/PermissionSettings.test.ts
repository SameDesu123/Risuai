import { afterEach, describe, expect, it, vi } from 'vitest'
import { mount, tick, unmount } from 'svelte'
import { language } from 'src/lang'
import { permissionSessionCache } from 'src/ts/plugins/apiV3/pluginPermissionStore'
import PermissionSettings from './PermissionSettings.svelte'

const { plugins, iterate, hasher, setItem, removeItem } = vi.hoisted(() => ({
    plugins: [] as { name: string, version: string, script: string, displayName?: string }[],
    iterate: vi.fn(),
    setItem: vi.fn(),
    removeItem: vi.fn(),
    hasher: vi.fn(async (bytes: Uint8Array) => new TextDecoder().decode(bytes)),
}))

vi.mock('src/ts/stores.svelte', () => ({ DBState: { db: { plugins } } }))
vi.mock('src/ts/parser/parser.svelte', () => ({ hasher }))
vi.mock('localforage', () => ({ default: { createInstance: () => ({ iterate, setItem, removeItem }) } }))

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
        expect(target.querySelector('dd span')?.textContent).toBe(labels.denied)
        expect(target.textContent).not.toContain(labels.empty)
    })

    it('updates the expanded list on a session decision without reading storage again', async () => {
        plugins.push({ name: 'Example', displayName: 'Example Plugin', version: '3.0', script: 'current' })
        iterate.mockImplementationOnce(async visit => {
            visit(true, 'previous_dbWrite')
            visit('always', 'v2:current_db')
        })
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('dd span')?.textContent).toBe(labels.allowed))
        const details = target.querySelector('details')!
        details.open = true
        expect(details.textContent).toContain('Example Plugin')
        expect(details.textContent).toContain(language.disabled)
        expect(details.textContent).toContain(labels.names.db)
        expect(details.textContent).not.toContain(labels.names.dbWrite)

        permissionSessionCache.set('current', 'db', false)
        permissionSessionCache.set('current', 'mainDom', 'reload')
        await tick()
        expect(target.querySelector('details')?.open).toBe(true)
        expect(Array.from(details.querySelectorAll('dd span'), row => row.textContent)).toEqual([
            labels.denied,
            labels.untilReload,
        ])
        expect(iterate).toHaveBeenCalledOnce()
        expect(hasher).toHaveBeenCalledOnce()
    })

    it('shows the deadline and updates when a timed permission expires while settings are open', async () => {
        plugins.push({ name: 'Timer', version: '3.0', script: 'timed' })
        const deadline = Date.now() + 500
        iterate.mockImplementationOnce(async visit => visit(deadline, 'v2:timed_db'))
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('dd span')?.textContent).toBe(
            labels.until.replace('{}', new Date(deadline).toLocaleString()),
        ))
        target.querySelector('button')!.click()
        await tick()
        expect(target.textContent).toContain(labels.revokeHint)
        await vi.waitFor(() => expect(target.querySelector('dd span')?.textContent).toBe(labels.expired))
        expect(target.querySelector('button')).toBeNull()
        expect(target.textContent).not.toContain(labels.revokeHint)
        expect(removeItem).not.toHaveBeenCalled()
        expect(iterate).toHaveBeenCalledOnce()
    })

    it('confirms duration changes and revocation without closing or reloading the plugin list', async () => {
        plugins.push({ name: 'Editor', version: '3.0', script: 'editor' })
        iterate.mockImplementationOnce(async visit => visit(true, 'editor_mainDom'))
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('select')).toBeTruthy())
        const details = target.querySelector('details')!
        details.open = true
        const select = target.querySelector('select')!
        const status = () => details.querySelector('dd span')?.textContent
        const choose = async (value: string) => {
            select.value = value
            select.dispatchEvent(new Event('change', { bubbles: true }))
            await tick()
        }
        const click = (text: string) => {
            Array.from(details.querySelectorAll('button')).find(b => b.textContent.trim() === text)!.click()
        }
        expect(select.value).toBe('')
        expect(select.querySelectorAll('optgroup option')).toHaveLength(7)
        expect(select.querySelector('option[value="revoke"]')).toBeNull()
        await choose('day')
        click(labels.revokeAction)
        await tick()
        expect(select.value).toBe('')
        expect(details.textContent).toContain(labels.revokeHint)
        expect(details.textContent).not.toContain(labels.durationHint)
        expect(setItem).not.toHaveBeenCalled()
        click(language.cancel)
        await tick()
        expect(select.value).toBe('')
        expect(removeItem).not.toHaveBeenCalled()

        await choose('threeMonths')
        expect(setItem).not.toHaveBeenCalled()
        expect(details.textContent).toContain(labels.durationHint)
        click(language.apply)
        await vi.waitFor(() => expect(select.value).toBe(''))
        expect(setItem).toHaveBeenCalledWith('v2:editor_mainDom', expect.any(Number))
        expect(removeItem).toHaveBeenCalledWith('editor_mainDom')
        removeItem.mockClear()
        expect(status()).toBe(labels.until.replace('{}', new Date(setItem.mock.calls[0][1]).toLocaleString()))

        click(labels.revokeAction)
        await tick()
        expect(removeItem).not.toHaveBeenCalled()
        removeItem.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('Locked'))
        click(labels.revoke)
        await vi.waitFor(() => expect(details.textContent).toContain(labels.revokeSaveError))
        expect(status()).toBe(labels.denied)
        click(labels.revoke)
        await vi.waitFor(() => expect(details.textContent).not.toContain(labels.revokeSaveError))
        expect(removeItem).toHaveBeenCalledWith('editor_mainDom')
        expect(removeItem).toHaveBeenCalledWith('v2:editor_mainDom')
        expect(details.querySelector('button')).toBeNull()
        await choose('reload')
        click(language.apply)
        await vi.waitFor(() => expect(status()).toBe(labels.untilReload))
        expect(details.querySelector('button')?.textContent.trim()).toBe(labels.revokeAction)
        expect(details.open).toBe(true)
        expect(iterate).toHaveBeenCalledOnce()
        expect(hasher).toHaveBeenCalledOnce()
    })

    it('keeps the current status and allows a retry after a failed write', async () => {
        plugins.push({ name: 'Retry', version: '3.0', script: 'retry' })
        iterate.mockImplementationOnce(async visit => visit(Date.now() - 1000, 'v2:retry_db'))
        setItem.mockRejectedValueOnce(new Error('Storage unavailable'))
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('dd span')?.textContent).toBe(labels.expired))
        const select = target.querySelector('select')!
        select.value = 'always'
        select.dispatchEvent(new Event('change', { bubbles: true }))
        await tick()
        target.querySelectorAll('button')[1].click()
        await vi.waitFor(() => expect(target.querySelector('[role="alert"]')?.textContent).toBe(labels.saveError))
        expect(target.querySelector('dd span')?.textContent).toBe(labels.expired)
        expect(select.disabled).toBe(false)
        target.querySelectorAll('button')[1].click()
        await vi.waitFor(() => expect(target.querySelector('dd span')?.textContent).toBe(labels.allowed))
        expect(target.querySelector('[role="alert"]')).toBeNull()
    })

    it('distinguishes a storage failure from an empty list', async () => {
        plugins.push({ name: 'Example', version: '3.0', script: 'example' })
        iterate.mockRejectedValueOnce(new Error('Storage unavailable'))
        page = mount(PermissionSettings, { target })
        await vi.waitFor(() => expect(target.querySelector('[role="alert"]')?.textContent).toBe(labels.error))
        expect(target.textContent).not.toContain(labels.empty)
    })
})
