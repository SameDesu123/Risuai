import { writable } from 'svelte/store'
import type { PermissionDuration } from './pluginPermissionDuration'

type Answer = PermissionDuration | false
type Prompt = { message: string, answer: (choice: Answer) => void }

export const pluginPermissionPrompt = writable<Prompt | null>(null)

// Separate from alertStore so an unrelated confirmation can never grant access.
let queue = Promise.resolve()
export function askPluginPermission(message: string): Promise<Answer> {
    const request = queue.then(() => new Promise<Answer>(resolve => {
        let answered = false
        const prompt: Prompt = {
            message,
            answer(choice) {
                if (answered) return
                answered = true
                pluginPermissionPrompt.set(null)
                resolve(choice)
            },
        }
        pluginPermissionPrompt.set(prompt)
    }))
    queue = request.then(() => {})
    return request
}
