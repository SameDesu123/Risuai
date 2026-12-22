import { invoke } from '@tauri-apps/api/core'
import { relaunch } from '@tauri-apps/plugin-process'

/**
 * Relaunches the Tauri app after it has started. A relaunched app gets the same command
 * line arguments again, so without the mark a file opened at startup would be imported twice.
 */
export async function relaunchApp() {
    try {
        await invoke('mark_startup_args_handled')
    } catch (error) {
        console.error(error)
    }
    await relaunch()
}
