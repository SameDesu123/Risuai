import { invoke } from "@tauri-apps/api/core"
import { getDatabase } from "./database.svelte"

/**
 * Replaces a file in the app data folder in one step (Tauri only), so an interrupted save
 * leaves the previous file intact instead of a cut-off one.
 *
 * @param path - Path relative to the app data folder. Its folder must exist.
 */
export async function writeSaveFile(path: string, data: Uint8Array) {
    await invoke('write_save_file', data, {
        headers: {
            path: encodeURIComponent(path),
            fsync: `${getDatabase()?.fsyncOnSave ?? true}`,
        }
    })
}
