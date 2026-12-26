import { afterEach, beforeEach, expect, it, vi } from 'vitest'

const state = vi.hoisted(() => ({
    db: { characters: [{ chaId: 'a', chats: [], chatPage: 0 }], botPresets: [] },
    init: vi.fn(),
    set: vi.fn(),
    write: vi.fn(),
    backup: vi.fn(),
    alert: vi.fn(),
}))

vi.mock('../platform', () => ({ isTauri: true }))
vi.mock('../util', () => ({ sleep: (ms: number) => new Promise((resolve) => setTimeout(resolve, ms)) }))
vi.mock('../stores.svelte', () => ({ DBState: { db: state.db }, selectedCharID: { subscribe: () => {} } }))
vi.mock('./database.svelte', () => ({ getDatabase: () => state.db }))
vi.mock('./autoStorage', () => ({ AutoStorage: class {} }))
vi.mock('./saveKV', () => ({ saveKV: { hasDirty: () => false, takeDirty: () => [], markDirty: vi.fn() } }))
vi.mock('./saveFile', () => ({ writeSaveFile: state.write }))
vi.mock('./risuSave', () => ({
    RisuSaveEncoder: class {
        splitChats = false
        init = state.init
        set = state.set
        encode() {
            return new ArrayBuffer(1)
        }
    },
}))
vi.mock('@tauri-apps/plugin-fs', () => ({
    BaseDirectory: { AppData: 0 },
    writeFile: state.backup,
    readDir: async () => [],
}))
vi.mock('@tauri-apps/api/webviewWindow', () => ({ getCurrentWebviewWindow: () => null }))
vi.mock('@tauri-apps/api/event', () => ({ listen: () => new Promise(() => {}) }))
vi.mock('../alert', () => ({ alertError: state.alert }))
vi.mock('../drive/drive', () => ({ syncDrive: vi.fn() }))
vi.mock('../kei/backup', () => ({ saveDbKei: vi.fn() }))
vi.mock('../update', () => ({}))
vi.mock('../plugins/plugins.svelte', () => ({}))
vi.mock('../parser/parser.svelte', () => ({}))
vi.mock('../characterCards', () => ({}))
vi.mock('../drive/accounter', () => ({}))
vi.mock('../gui/animation', () => ({}))
vi.mock('../gui/colorscheme', () => ({}))
vi.mock('../gui/guisize', () => ({}))
vi.mock('../observer.svelte', () => ({}))
vi.mock('../characters', () => ({}))
vi.mock('../hotkey', () => ({}))
vi.mock('../process/modules', () => ({}))
vi.mock('../process/coldstorage.svelte', () => ({}))
vi.mock('./nodeStorage', () => ({}))
vi.mock('./opfsStorage', () => ({}))
vi.mock('src/lang', () => ({}))

import { saveDb, saving } from '../globalApi.svelte'
import { beginTauriSave } from './tauriRestore'

beforeEach(() => {
    vi.resetAllMocks()
    vi.useFakeTimers()
    vi.stubGlobal('BroadcastChannel', undefined)
    vi.stubGlobal('safeStructuredClone', structuredClone)
    vi.spyOn(console, 'error').mockImplementation(() => {})
})

afterEach(() => {
    vi.useRealTimers()
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
})

it('retries a failed primary write without another edit and stops on success', async () => {
    state.write.mockRejectedValueOnce('rename failed')
    void saveDb()
    await vi.advanceTimersByTimeAsync(1500)
    expect(state.write).toHaveBeenCalledOnce()
    await vi.advanceTimersByTimeAsync(20000)
    expect(state.write).toHaveBeenCalledTimes(2)
    expect(state.set.mock.calls[1][1].character).toEqual(['a'])
    expect(state.backup).toHaveBeenCalledOnce()
})

it('rebuilds the encoder after a remote write fails during initialization', async () => {
    state.init.mockRejectedValueOnce('disk full')
    void saveDb()
    await vi.advanceTimersByTimeAsync(3000)
    expect(state.init).toHaveBeenLastCalledWith(
        state.db,
        expect.objectContaining({ skipRemoteSavingOnCharacters: false })
    )
    expect(state.write).toHaveBeenCalledOnce()
})

it('backs off and reports a persistent failure once while idle', async () => {
    state.write.mockRejectedValue('disk full')
    void saveDb()
    await vi.advanceTimersByTimeAsync(27000)
    expect(state.write).toHaveBeenCalledTimes(6)
    expect(state.alert).toHaveBeenCalledExactlyOnceWith('disk full')
})

it('does not repeat the primary write when only the backup failed', async () => {
    state.backup.mockRejectedValueOnce('backup failed')
    void saveDb()
    await vi.advanceTimersByTimeAsync(20000)
    expect(state.write).toHaveBeenCalledOnce()
})

it('keeps the saving icon visible for a moment without blocking a restore', async () => {
    void saveDb()
    for (let i = 0; i < 30 && state.backup.mock.calls.length === 0; i++) {
        await vi.advanceTimersByTimeAsync(100)
    }
    expect(state.backup).toHaveBeenCalledOnce()
    expect(saving.state).toBe(true)
    const finish = beginTauriSave()
    expect(finish).toBeTypeOf('function')
    finish()
    await vi.advanceTimersByTimeAsync(350)
    expect(saving.state).toBe(true)
    await vi.advanceTimersByTimeAsync(200)
    expect(saving.state).toBe(false)
})
