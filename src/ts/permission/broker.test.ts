import { describe, expect, it, vi } from 'vitest'
import { PermissionBroker, type PermissionStore, type PermissionSubject } from './broker'

const DAY = 24 * 60 * 60 * 1000

const registry = {
    plugin: {
        timed: { lifetime: 3 * DAY, consent: (plugin: PermissionSubject) => `timed for ${plugin.name}?` },
        kept: { lifetime: 'persistent' as const, consent: (plugin: PermissionSubject) => `kept for ${plugin.name}?` },
    },
    tool: {
        modify: { lifetime: 'once' as const, consent: (_: PermissionSubject, action: string) => `${action}?` },
    },
}

const plugin = { kind: 'plugin' as const, id: 'hash', name: 'Demo' }

/** Stands in for the disk, so a second broker on the same store behaves like a restarted app. */
const createStore = () => {
    const grants = new Map<string, number>()
    const key = (subject: PermissionSubject, permission: string) => `${subject.id}_${permission}`
    const store: PermissionStore = {
        grantedAt: async (subject, permission) => grants.get(key(subject, permission)),
        grant: async (subject, permission, at) => void grants.set(key(subject, permission), at),
        forget: async (subject, permission) => void grants.delete(key(subject, permission)),
    }
    return { store, grants }
}

const start = (store: PermissionStore, prompt: (message: string) => Promise<boolean>, now = 0) =>
    new PermissionBroker({ registry, store, prompt, now: () => now })

describe('request', () => {
    it('asks once, then returns the same answer for the rest of the session', async () => {
        const prompt = vi.fn(async () => true)
        const permissions = start(createStore().store, prompt).for(plugin)

        expect(await permissions.status('timed')).toBe('notDetermined')
        expect(await permissions.request('timed')).toBe(true)
        expect(await permissions.request('timed')).toBe(true)

        expect(await permissions.status('timed')).toBe('granted')
        expect(prompt).toHaveBeenCalledExactlyOnceWith('timed for Demo?')
    })

    it('does not ask again after a denial, but asks again after a restart', async () => {
        const { store, grants } = createStore()
        const deny = vi.fn(async () => false)
        const permissions = start(store, deny).for(plugin)

        expect(await permissions.request('kept')).toBe(false)
        expect(await permissions.request('kept')).toBe(false)
        expect(await permissions.status('kept')).toBe('denied')
        expect(deny).toHaveBeenCalledOnce()
        expect(grants.size).toBe(0)

        expect(await start(store, deny).for(plugin).status('kept')).toBe('notDetermined')
    })

    it('keeps a grant after a restart until its lifetime is over', async () => {
        const { store } = createStore()
        const allow = async () => true
        const first = start(store, allow, 0).for(plugin)
        await first.request('timed')
        await first.request('kept')

        const prompt = vi.fn(async () => false)
        const within = start(store, prompt, 3 * DAY).for(plugin)
        expect(await within.request('timed')).toBe(true)
        expect(prompt).not.toHaveBeenCalled()

        const after = start(store, prompt, 3 * DAY + 1).for(plugin)
        expect(await after.status('timed')).toBe('notDetermined')
        expect(await after.request('timed')).toBe(false)
        expect(prompt).toHaveBeenCalledOnce()
        expect(await after.request('kept')).toBe(true)
    })

    it('always asks for a permission that is granted once, and passes the detail on', async () => {
        const { store, grants } = createStore()
        const prompt = vi.fn(async () => true)
        const permissions = start(store, prompt).for({ kind: 'tool', id: 'tool', name: 'tool' })

        await permissions.request('modify', 'rename')
        await permissions.request('modify', 'delete')

        expect(prompt.mock.calls).toEqual([['rename?'], ['delete?']])
        expect(await permissions.status('modify')).toBe('notDetermined')
        expect(grants.size).toBe(0)
    })

    it.each(['unknown', 'constructor', '__proto__'])('never grants or asks for %s', async (name) => {
        const prompt = vi.fn(async () => true)
        const permissions = start(createStore().store, prompt).for(plugin)

        expect(await permissions.request(name as 'timed')).toBe(false)
        expect(await permissions.status(name as 'timed')).toBe('restricted')
        expect(prompt).not.toHaveBeenCalled()
    })

    it('does not share answers between subjects or permissions', async () => {
        const permissions = start(createStore().store, async (message) => message === 'timed for Demo?')

        expect(await permissions.for(plugin).request('timed')).toBe(true)
        expect(await permissions.for(plugin).request('kept')).toBe(false)
        expect(await permissions.for({ ...plugin, id: 'changed-script' }).status('timed')).toBe('notDetermined')
    })
})

describe('simultaneous requests', () => {
    const createManualPrompt = () => {
        const open: { message: string; answer: (granted: boolean) => void; fail: (error: Error) => void }[] = []
        const prompt = (message: string) =>
            new Promise<boolean>((answer, fail) => {
                open.push({ message, answer, fail })
            })
        return { open, prompt }
    }

    it('asks one question at a time and gives each request its own answer', async () => {
        const { open, prompt } = createManualPrompt()
        const permissions = start(createStore().store, prompt).for(plugin)

        const timed = permissions.request('timed')
        const kept = permissions.request('kept')
        await vi.waitFor(() => expect(open).toHaveLength(1))
        await new Promise((resolve) => setTimeout(resolve, 10))
        expect(open.map(({ message }) => message)).toEqual(['timed for Demo?'])

        open[0].answer(true)
        await vi.waitFor(() => expect(open).toHaveLength(2))
        open[1].answer(false)

        expect(await Promise.all([timed, kept])).toEqual([true, false])
    })

    it('asks once when the same permission is requested several times', async () => {
        const { open, prompt } = createManualPrompt()
        const permissions = start(createStore().store, prompt).for(plugin)

        const requests = [permissions.request('timed'), permissions.request('timed')]
        await vi.waitFor(() => expect(open).toHaveLength(1))
        open[0].answer(true)

        expect(await Promise.all(requests)).toEqual([true, true])
        expect(open).toHaveLength(1)
    })

    it('continues with the next question when a prompt fails', async () => {
        const { open, prompt } = createManualPrompt()
        const permissions = start(createStore().store, prompt).for(plugin)

        const timed = permissions.request('timed')
        const kept = permissions.request('kept')
        await vi.waitFor(() => expect(open).toHaveLength(1))
        open[0].fail(new Error('prompt failed'))
        await expect(timed).rejects.toThrow('prompt failed')

        await vi.waitFor(() => expect(open).toHaveLength(2))
        open[1].answer(true)
        expect(await kept).toBe(true)
        expect(await permissions.status('timed')).toBe('notDetermined')
    })
})

describe('guard', () => {
    it('runs the action only when the permission is granted', async () => {
        const action = vi.fn(() => 'done')
        const allowed = start(createStore().store, async () => true).for(plugin)
        const denied = start(createStore().store, async () => false).for(plugin)

        expect(await denied.guard('kept', action, 'skipped')).toBe('skipped')
        expect(action).not.toHaveBeenCalled()
        expect(await allowed.guard('kept', action, 'skipped')).toBe('done')
    })
})

describe('managing answers', () => {
    it('revoke denies the rest of the session and forgets the stored grant', async () => {
        const { store, grants } = createStore()
        const prompt = vi.fn(async () => true)
        const permissions = start(store, prompt).for(plugin)
        await permissions.request('kept')

        await permissions.revoke('kept')

        expect(await permissions.request('kept')).toBe(false)
        expect(prompt).toHaveBeenCalledOnce()
        expect(grants.size).toBe(0)
    })

    it('reset makes the next request ask again', async () => {
        const answers = [false, true]
        const permissions = start(createStore().store, async () => answers.shift()).for(plugin)
        expect(await permissions.request('kept')).toBe(false)

        await permissions.reset('kept')

        expect(await permissions.status('kept')).toBe('notDetermined')
        expect(await permissions.request('kept')).toBe(true)
    })

    it('lists every permission of the subject with its status', async () => {
        const permissions = start(createStore().store, async () => true).for(plugin)
        await permissions.request('kept')

        expect(await permissions.list()).toEqual([
            { permission: 'timed', status: 'notDetermined' },
            { permission: 'kept', status: 'granted' },
        ])
    })
})
