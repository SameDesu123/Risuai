/**
 * What is known about a permission. The words mean the same everywhere in `src/ts/permission`:
 * - `notDetermined`: nobody has answered yet, or the last answer has expired. A request will ask.
 * - `granted` / `denied`: already answered. A request returns the answer without asking again.
 * - `restricted`: it can never be granted here, so asking is pointless.
 */
export type PermissionStatus = 'notDetermined' | 'granted' | 'denied' | 'restricted'

/** Who is asking. `id` is what the decision belongs to, `name` is only for display. */
export interface PermissionSubject<Kind extends string = string> {
    kind: Kind
    id: string
    name: string
}

export interface PermissionDefinition {
    /**
     * How long a grant is kept:
     * - `once`: never kept, every request asks.
     * - `persistent`: kept until it is revoked.
     * - a number: kept for that many milliseconds.
     *
     * Declared here rather than at the call sites, so no call path can skip the expiry.
     */
    lifetime: 'once' | 'persistent' | number
    /** The question shown to the user. Called when asking, so it follows the current UI language. */
    consent: (subject: PermissionSubject, ...detail: any[]) => string
}

/** Permission definitions, grouped by the kind of subject that can hold them. */
export type PermissionRegistry = Record<string, Record<string, PermissionDefinition>>

/** Keeps grants between sessions. Denials are never stored. */
export interface PermissionStore {
    grantedAt(subject: PermissionSubject, permission: string): Promise<number | undefined>
    grant(subject: PermissionSubject, permission: string, at: number): Promise<void>
    forget(subject: PermissionSubject, permission: string): Promise<void>
}

export type PermissionPrompt = (message: string) => Promise<boolean>

type DetailOf<Definition> = Definition extends {
    consent: (subject: PermissionSubject, ...detail: infer Detail) => string
}
    ? Detail
    : never

type SubjectSource<Kind extends string> = PermissionSubject<Kind> | (() => Promise<PermissionSubject<Kind>>)

export class PermissionBroker<Registry extends PermissionRegistry> {
    #registry: Registry
    #store: PermissionStore
    #prompt: PermissionPrompt
    #now: () => number
    /** Answers of this session. They stay valid until reload even if the stored grant expires meanwhile. */
    #decisions = new Map<string, boolean>()
    #pending = new Map<string, Promise<boolean>>()
    #lastPrompt: Promise<unknown> = Promise.resolve()

    constructor(options: {
        registry: Registry
        store: PermissionStore
        prompt: PermissionPrompt
        now?: () => number
    }) {
        this.#registry = options.registry
        this.#store = options.store
        this.#prompt = options.prompt
        this.#now = options.now ?? Date.now
    }

    /**
     * The permissions of one subject. Pass a function when the subject is expensive to
     * identify; it is only called once a permission is actually used.
     */
    for<Kind extends keyof Registry & string>(source: SubjectSource<Kind>) {
        type Permissions = Registry[Kind]
        type Name = keyof Permissions & string
        const resolve = async () => (typeof source === 'function' ? source() : source)

        const request = async <N extends Name>(permission: N, ...detail: DetailOf<Permissions[N]>) =>
            this.#request(await resolve(), permission, detail)

        return {
            /** Looks up the status without asking the user. */
            status: async (permission: Name) => this.#status(await resolve(), permission),

            /** Whether the action may run. Asks the user only while the status is `notDetermined`. */
            request,

            /** Runs `action` only if the permission is granted, and returns `denied` otherwise. */
            guard: async <T>(permission: Name, action: () => T | Promise<T>, denied: T): Promise<T> =>
                (await this.#request(await resolve(), permission, [])) ? action() : denied,

            /** Every permission this subject could hold, with its status. */
            list: async () => {
                const subject = await resolve()
                const names = Object.keys(this.#registry[subject.kind]) as Name[]
                return Promise.all(
                    names.map(async (permission) => ({
                        permission,
                        status: await this.#status(subject, permission),
                    })),
                )
            },

            /** Takes a grant back. Denied for the rest of the session, asked again in the next one. */
            revoke: async (permission: Name) => {
                const subject = await resolve()
                await this.#settled(subject, permission)
                this.#decisions.set(keyOf(subject, permission), false)
                await this.#store.forget(subject, permission)
            },

            /** Forgets the answer, so the next request asks again. */
            reset: async (permission: Name) => {
                const subject = await resolve()
                await this.#settled(subject, permission)
                this.#decisions.delete(keyOf(subject, permission))
                await this.#store.forget(subject, permission)
            },
        }
    }

    // Names can come from plugins at runtime, so they are looked up instead of trusted.
    #definition(subject: PermissionSubject, permission: string): PermissionDefinition | undefined {
        const permissions = this.#registry[subject.kind]
        return Object.hasOwn(permissions, permission) ? permissions[permission] : undefined
    }

    async #status(subject: PermissionSubject, permission: string): Promise<PermissionStatus> {
        const definition = this.#definition(subject, permission)
        if (!definition) {
            return 'restricted'
        }
        if (definition.lifetime === 'once') {
            return 'notDetermined'
        }
        const decision = this.#decisions.get(keyOf(subject, permission))
        if (decision !== undefined) {
            return decision ? 'granted' : 'denied'
        }
        const grantedAt = await this.#store.grantedAt(subject, permission)
        if (grantedAt === undefined) {
            return 'notDetermined'
        }
        const expired = definition.lifetime !== 'persistent' && this.#now() - grantedAt > definition.lifetime
        return expired ? 'notDetermined' : 'granted'
    }

    async #request(subject: PermissionSubject, permission: string, detail: unknown[]): Promise<boolean> {
        const definition = this.#definition(subject, permission)
        if (!definition) {
            return false
        }
        const ask = () => this.#ask(definition.consent(subject, ...detail))
        if (definition.lifetime === 'once') {
            return ask()
        }

        // Concurrent requests for the same permission share one answer instead of asking twice.
        const key = keyOf(subject, permission)
        let pending = this.#pending.get(key)
        if (!pending) {
            pending = this.#decide(subject, permission, ask).finally(() => this.#pending.delete(key))
            this.#pending.set(key, pending)
        }
        return pending
    }

    async #decide(subject: PermissionSubject, permission: string, ask: () => Promise<boolean>): Promise<boolean> {
        const status = await this.#status(subject, permission)
        const asked = status === 'notDetermined'
        const granted = asked ? await ask() : status === 'granted'
        this.#decisions.set(keyOf(subject, permission), granted)
        if (asked && granted) {
            await this.#store.grant(subject, permission, this.#now())
        }
        return granted
    }

    /** Shows one question at a time, so an answer can never be taken for a different question. */
    #ask(message: string): Promise<boolean> {
        const answer = this.#lastPrompt.then(() => this.#prompt(message))
        this.#lastPrompt = answer.catch(() => {})
        return answer
    }

    async #settled(subject: PermissionSubject, permission: string): Promise<void> {
        await this.#pending.get(keyOf(subject, permission))?.catch(() => {})
    }
}

function keyOf(subject: PermissionSubject, permission: string): string {
    return `${subject.kind}:${subject.id}:${permission}`
}
