import { beforeEach, expect, test, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
    queue: [] as string[],
    listener: null as null | (() => void),
    didFirstSetup: true,
    readFile: vi.fn(async (path: string) => new TextEncoder().encode(path)),
    importFile: vi.fn(async (_name: string, _data: Uint8Array) => {}),
    getRealmInfo: vi.fn(async (_id: string) => {}),
    alertError: vi.fn(),
}))

vi.mock('@tauri-apps/api/core', () => ({
    invoke: async (command: string) => {
        expect(command).toBe('take_open_requests')
        return mocks.queue.splice(0)
    },
}))
vi.mock('@tauri-apps/api/event', () => ({
    listen: async (event: string, listener: () => void) => {
        expect(event).toBe('open-requests')
        mocks.listener = listener
        return () => {}
    },
}))
vi.mock('@tauri-apps/plugin-fs', () => ({ readFile: mocks.readFile }))
vi.mock('./alert', () => ({ alertError: mocks.alertError }))
vi.mock('./characterCards', () => ({ importFile: mocks.importFile, getRealmInfo: mocks.getRealmInfo }))
vi.mock('./globalApi.svelte', () => ({ checkCharOrder: vi.fn() }))
vi.mock('./storage/database.svelte', () => ({ getDatabase: () => ({ didFirstSetup: mocks.didFirstSetup }) }))

import { startOpenRequests } from './openRequests'

const importedNames = () => mocks.importFile.mock.calls.map(([name]) => name)

beforeEach(() => {
    mocks.queue = []
    mocks.listener = null
    mocks.didFirstSetup = true
    vi.clearAllMocks()
})

test('imports files queued before startup, from Windows and Unix paths', async () => {
    mocks.queue = ['C:\\Users\\me\\My Cards\\Alice.CHARX', '/home/me/mods/Tool.risum']
    await startOpenRequests()
    expect(mocks.readFile.mock.calls.map(([path]) => path)).toEqual([
        'C:\\Users\\me\\My Cards\\Alice.CHARX',
        '/home/me/mods/Tool.risum',
    ])
    expect(importedNames()).toEqual(['Alice.charx', 'Tool.risum'])
})

test('imports files that arrive while the app is running', async () => {
    await startOpenRequests()
    expect(importedNames()).toEqual([])
    mocks.queue = ['/tmp/b.risup']
    mocks.listener()
    await vi.waitFor(() => expect(importedNames()).toEqual(['b.risup']))
})

test('shows a realm link instead of downloading it, and ignores other links', async () => {
    mocks.queue = ['risuailocal://realm/abc-123', 'risuailocal://realm/../x']
    await startOpenRequests()
    expect(mocks.getRealmInfo.mock.calls).toEqual([['abc-123']])
    expect(mocks.readFile).not.toHaveBeenCalled()
})

test('one failing file does not stop the next one', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    mocks.importFile.mockRejectedValueOnce(new Error('broken'))
    mocks.queue = ['/tmp/bad.charx', '/tmp/good.charx']
    await startOpenRequests()
    expect(importedNames()).toEqual(['bad.charx', 'good.charx'])
    expect(mocks.alertError).toHaveBeenCalledOnce()
})

test('keeps the requests queued until the first setup is done', async () => {
    mocks.didFirstSetup = false
    mocks.queue = ['/tmp/a.charx']
    await startOpenRequests()
    expect(mocks.queue).toEqual(['/tmp/a.charx'])
})
