import { relaunch } from '@tauri-apps/plugin-process'
import { writeSaveFile } from './saveFile'

let restoring = false
let activeSave: Promise<void> | undefined

// Cover encoding too: it may write remote blocks before the primary file.
export function beginTauriSave() {
    if (restoring || activeSave) return null
    let finish: () => void
    activeSave = new Promise<void>((resolve) => {
        finish = resolve
    })
    return () => {
        activeSave = undefined
        finish()
    }
}

export async function restoreTauriDatabase(data: Uint8Array, onCommitted?: () => void) {
    if (restoring) throw new Error('A restore is already in progress')
    restoring = true
    try {
        await activeSave
        await writeSaveFile('database/database.bin', data)
    } catch (error) {
        restoring = false
        throw error
    }

    // Only the next app instance should load the restored DB and KV. Keep the old
    // instance from writing its in-memory snapshot even if relaunch fails.
    try {
        onCommitted?.()
    } finally {
        try {
            await relaunch()
        } catch (error) {
            console.error('Relaunch failed after restoring the database', error)
            location.reload()
        }
    }
}
