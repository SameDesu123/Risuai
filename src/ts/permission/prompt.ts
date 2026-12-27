import { get, writable } from 'svelte/store'

interface OpenPermissionPrompt {
    message: string
    answer: (granted: boolean) => void
}

/**
 * The question currently on screen, rendered by `PermissionPrompt.svelte`.
 * Kept apart from `alertStore`: any code, including plugins, can replace an open alert,
 * and the answer to the new alert would then also count as consent.
 */
export const permissionPromptStore = writable<OpenPermissionPrompt | null>(null)

export function promptForPermission(message: string): Promise<boolean> {
    return new Promise((resolve) => {
        const prompt: OpenPermissionPrompt = {
            message,
            answer: (granted) => {
                // A late event from an answered prompt must not close the one after it.
                if (get(permissionPromptStore) === prompt) {
                    permissionPromptStore.set(null)
                    resolve(granted)
                }
            },
        }
        permissionPromptStore.set(prompt)
    })
}

export function isPermissionPromptOpen(): boolean {
    return get(permissionPromptStore) !== null
}
