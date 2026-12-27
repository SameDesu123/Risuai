import { expect, it, vi } from 'vitest'

vi.mock('src/ts/parser/parser.svelte', () => ({ hasher: vi.fn() }))

import { createPluginSubject } from './pluginPermissions'

it('hashes the plugin script only once, and only when a permission is used', async () => {
    const hash = vi.fn(async (data: Uint8Array) => `hash of ${new TextDecoder().decode(data)}`)
    const subject = createPluginSubject({ name: 'Demo', script: 'plugin-script' }, hash)
    expect(hash).not.toHaveBeenCalled()

    const subjects = await Promise.all([subject(), subject(), subject()])

    expect(subjects[0]).toEqual({ kind: 'plugin', id: 'hash of plugin-script', name: 'Demo' })
    expect(new Set(subjects).size).toBe(1)
    expect(hash).toHaveBeenCalledOnce()
})
