import { beforeEach, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
    invoke: vi.fn(),
    db: undefined as { fsyncOnSave?: boolean } | undefined,
}))

vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('./database.svelte', () => ({ getDatabase: () => mocks.db }))

import { writeSaveFile } from './saveFile'

beforeEach(() => {
    mocks.invoke.mockReset()
})

it.each([
    { db: undefined, fsync: 'true' },
    { db: {}, fsync: 'true' },
    { db: { fsyncOnSave: true }, fsync: 'true' },
    { db: { fsyncOnSave: false }, fsync: 'false' },
])('passes fsync=$fsync for $db', async ({ db, fsync }) => {
    mocks.db = db
    const data = new Uint8Array([1, 2, 3])
    await writeSaveFile('remotes/한글 1.local.bin', data)
    expect(mocks.invoke).toHaveBeenCalledExactlyOnceWith('write_save_file', data, {
        headers: { path: 'remotes%2F%ED%95%9C%EA%B8%80%201.local.bin', fsync },
    })
})

it('reports a failed write to the caller', async () => {
    mocks.invoke.mockRejectedValue('failed to save database/database.bin: disk full')
    await expect(writeSaveFile('database/database.bin', new Uint8Array())).rejects.toBe(
        'failed to save database/database.bin: disk full'
    )
})

it('keeps a committed restore successful when directory sync fails', async () => {
    const warning = 'Replaced database.bin but could not sync its directory'
    const log = vi.spyOn(console, 'warn').mockImplementation(() => {})
    try {
        mocks.invoke.mockResolvedValueOnce(warning)
        await expect(writeSaveFile('database/database.bin', new Uint8Array([1]))).resolves.toBeUndefined()
        expect(log).toHaveBeenCalledExactlyOnceWith(warning)
    } finally {
        log.mockRestore()
    }
})
