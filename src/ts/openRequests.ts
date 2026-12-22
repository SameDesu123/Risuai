import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { readFile } from '@tauri-apps/plugin-fs'
import { alertError } from './alert'
import { getRealmInfo, importFile } from './characterCards'
import { checkCharOrder } from './globalApi.svelte'
import { getDatabase } from './storage/database.svelte'

const REALM_LINK = /^risuailocal:\/\/realm\/([\w-]+)\/?$/

let running: Promise<void> = Promise.resolve()

/**
 * Tauri only. Opens the files and realm links the OS passed to the app (double-clicked
 * files, "Open with", deep links), then keeps opening the ones that arrive later.
 * main.rs collects them, so nothing is lost when they arrive before this runs.
 */
export async function startOpenRequests() {
    await listen('open-requests', () => {
        handleOpenRequests()
    })
    await handleOpenRequests()
}

function handleOpenRequests(): Promise<void> {
    // One at a time, so the import dialogs do not replace each other
    running = running.then(async () => {
        // Before the first setup the requests stay queued in main.rs
        if (!getDatabase().didFirstSetup) {
            return
        }
        const requests = await invoke<string[]>('take_open_requests')
        for (const request of requests) {
            try {
                await openRequest(request)
            } catch (error) {
                console.error(error)
                alertError(error)
            }
        }
    }).catch(console.error)
    return running
}

async function openRequest(request: string) {
    const realmLink = REALM_LINK.exec(request)
    if (realmLink) {
        // Any web page can link here, so show the character and let the user download it
        await getRealmInfo(realmLink[1])
        return
    }
    if (request.startsWith('risuailocal:')) {
        return
    }
    // The importers check the extension in lower case
    const name = request.split(/[\\/]/).pop().replace(/\.[^.]+$/, (ext) => ext.toLowerCase())
    await importFile(name, await readFile(request))
    checkCharOrder()
}
