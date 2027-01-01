import { afterEach, expect, it, vi } from 'vitest'
import { get } from 'svelte/store'
import { mount, tick, unmount } from 'svelte'
import { askPluginPermission, pluginPermissionPrompt } from 'src/ts/plugins/apiV3/pluginPermissionPrompt'
import PluginPermissionPrompt from './PluginPermissionPrompt.svelte'

let page: ReturnType<typeof mount>
afterEach(async () => {
    if (page) await unmount(page)
    page = undefined
})

it('focuses the 30-day selection, waits for a deliberate click and returns the selected duration', async () => {
    const answer = vi.fn()
    page = mount(PluginPermissionPrompt, { target: document.body, props: { message: 'Example', answer } })
    await tick()
    const dialog = document.querySelector('dialog')!
    const select = dialog.querySelector('select')!
    const allow = dialog.querySelectorAll('button')[1]
    expect(dialog.open).toBe(true)
    expect(document.activeElement).toBe(select)
    expect(select.options.length).toBe(7)
    expect(select.value).toBe('thirtyDays')
    expect(allow.disabled).toBe(true)
    select.value = 'threeMonths'
    select.dispatchEvent(new Event('change', { bubbles: true }))
    await vi.waitFor(() => expect(allow.disabled).toBe(false))
    expect(answer).not.toHaveBeenCalled()
    allow.click()
    expect(answer).toHaveBeenCalledWith('threeMonths')
})

it('treats dialog dismissal as denial', async () => {
    const answer = vi.fn()
    page = mount(PluginPermissionPrompt, { target: document.body, props: { message: 'Example', answer } })
    await tick()
    document.querySelector('dialog')!.close()
    await vi.waitFor(() => expect(answer).toHaveBeenCalledWith(false))
})

it('queues separate prompts and ignores a late answer from an earlier dialog', async () => {
    const first = askPluginPermission('One')
    const second = askPluginPermission('Two')
    await tick()
    const prompt = get(pluginPermissionPrompt)!
    expect(prompt.message).toBe('One')
    prompt.answer(false)
    expect(await first).toBe(false)
    await tick()
    prompt.answer('always')
    expect(get(pluginPermissionPrompt)?.message).toBe('Two')
    get(pluginPermissionPrompt)!.answer('reload')
    expect(await second).toBe('reload')
    expect(get(pluginPermissionPrompt)).toBeNull()
})
