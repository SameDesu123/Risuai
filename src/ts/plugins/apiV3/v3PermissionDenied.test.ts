import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { RisuPlugin } from '../plugins.svelte'

const host = vi.hoisted(() => ({ api: undefined as any }))

// The sandbox needs a real browser, so the API it would expose is captured instead.
vi.mock('./factory', () => ({
    SandboxHost: class {
        constructor(api: any) {
            host.api = api
        }

        run() {}

        terminate() {}
    },
}))

vi.mock('src/ts/stores.svelte', async () => {
    const { writable } = await import('svelte/store')
    return {
        DBState: { db: {} },
        selIdState: { selId: -1 },
        selectedCharID: writable(-1),
        alertStore: writable({ type: 'none', msg: 'n' }),
        bodyIntercepterStore: [],
    }
})

vi.mock('src/ts/permission/prompt', async (importOriginal) => ({
    ...(await importOriginal<typeof import('src/ts/permission/prompt')>()),
    promptForPermission: vi.fn(),
}))

import { bodyIntercepterStore, DBState, selectedCharID } from 'src/ts/stores.svelte'
import { promptForPermission } from 'src/ts/permission/prompt'
import { executePluginV3, getV3PluginInstance } from './v3.svelte'

let scripts = 0
let name: string

/** Every plugin gets its own script, since answers are remembered per script. */
const startPlugin = async (granted: boolean) => {
    vi.mocked(promptForPermission).mockResolvedValue(granted)
    name = `permission-test-${++scripts}`
    const plugin: RisuPlugin = {
        name,
        script: `// ${scripts}`,
        arguments: {},
        realArg: {},
        customLink: [],
        argMeta: {},
        version: '3.0',
    }
    await executePluginV3(plugin)
    return host.api
}

const createCharacter = (name: string) => ({ name, chats: [{ message: [], note: '' }], chatPage: 0 })

beforeEach(() => {
    DBState.db = { characters: [createCharacter('before')], plugins: [], temperature: 1 } as any
    selectedCharID.set(0)
})

afterEach(() => {
    getV3PluginInstance(name)?.host.terminate()
    vi.mocked(promptForPermission).mockReset()
})

describe('writes', () => {
    const writes: [string, (api: any) => Promise<unknown>][] = [
        ['setCharacter', (api) => api.setCharacter(createCharacter('after'))],
        ['setChar', (api) => api.setChar(createCharacter('after'))],
        ['setCharacterToIndex', (api) => api.setCharacterToIndex(0, createCharacter('after'))],
        ['setChatToIndex', (api) => api.setChatToIndex(0, 0, { message: [], note: 'after' })],
        ['setDatabaseLite', (api) => api.setDatabaseLite({ temperature: 2 })],
        ['setDatabase', (api) => api.setDatabase({ temperature: 2 })],
        ['patchDatabase', (api) => api.patchDatabase([{ op: 'replace', path: ['temperature'], value: 2 }])],
    ]

    it.each(writes)('%s resolves to false and changes nothing when declined', async (_, write) => {
        const before = JSON.stringify(DBState.db)

        expect(await write(await startPlugin(false))).toBe(false)
        expect(JSON.stringify(DBState.db)).toBe(before)
    })

    it.each(writes)('%s resolves to true when allowed', async (_, write) => {
        const before = JSON.stringify(DBState.db)

        expect(await write(await startPlugin(true))).toBe(true)
        expect(JSON.stringify(DBState.db)).not.toBe(before)
    })
})

describe('registrations', () => {
    it.each([
        ['addRisuReplacer', 'beforeRequest'],
        ['addRisuChatListener', 'output'],
    ])('%s tells whether it was added', async (method, mode) => {
        expect(await (await startPlugin(false))[method](mode, () => {})).toBe(false)
        expect(await (await startPlugin(true))[method](mode, () => {})).toBe(true)
    })

    it('registerBodyIntercepter resolves to null when declined', async () => {
        const before = bodyIntercepterStore.length

        expect(await (await startPlugin(false)).registerBodyIntercepter(() => {})).toBeNull()
        expect(bodyIntercepterStore.length).toBe(before)
    })
})

describe('reads and actions', () => {
    it.each([
        ['getDatabase'],
        ['getRootDocument'],
        ['getFetchLogs'],
        ['readInlay', 'id'],
        ['createInlay', 'data:image/png;base64,'],
        ['createEmbeddingIndex'],
    ])('%s resolves to null when declined', async (method, ...args) => {
        expect(await (await startPlugin(false))[method](...args)).toBeNull()
    })

    it('sendChat resolves to false when declined', async () => {
        expect(await (await startPlugin(false)).sendChat('hi')).toBe(false)
    })

    it('an embedding index stops adding texts once the permission is revoked', async () => {
        const { pluginPermissions } = await import('./pluginPermissions')
        const api = await startPlugin(true)
        const index = await api.createEmbeddingIndex()
        expect(await index.addText([])).toBe(true)

        await pluginPermissions({ name, script: `// ${scripts}` }).revoke('embedding')

        expect(await index.addText(['text'])).toBe(false)
    })

    it('reports a denial through request and query', async () => {
        const api = await startPlugin(false)

        expect(await api.requestPluginPermission('db')).toBe(false)
        expect(await api.queryPluginPermission('db')).toBe('denied')
    })
})
