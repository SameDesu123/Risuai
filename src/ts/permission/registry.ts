import { language } from 'src/lang'
import type { PermissionRegistry, PermissionSubject } from './broker'

const THREE_DAYS = 3 * 24 * 60 * 60 * 1000

const aboutPlugin = (text: () => string) => (plugin: PermissionSubject) => text().replace('{}', () => plugin.name)

/**
 * Every permission Risuai asks the user for.
 * To add one, add an entry here and request it with `permissions.for(subject).request(name)`.
 */
export const permissionRegistry = {
    /** Asked by API v3 plugins. Names are also listed in plugins.md and risuai.d.ts. */
    plugin: {
        db: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.getFullDatabaseConsent) },
        dbWrite: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.dbWriteConsent) },
        provider: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.providerPermissionConsent) },
        replacer: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.replacerPermissionConsent) },
        embedding: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.embeddingConsent) },
        inlay: { lifetime: THREE_DAYS, consent: aboutPlugin(() => language.inlayPermissionConsent) },
        fetchLogs: { lifetime: 'persistent', consent: aboutPlugin(() => language.fetchLogConsent) },
        mainDom: { lifetime: 'persistent', consent: aboutPlugin(() => language.mainDomAccessConsent) },
        sendChat: { lifetime: 'persistent', consent: aboutPlugin(() => language.sendChatConsent) },
    },
    /** Asked when a model calls one of the built-in MCP tools. The subject is the tool. */
    mcp: {
        modify: {
            lifetime: 'once',
            consent: (tool: PermissionSubject, action: string) =>
                language.mcpAccessPrompt.replace('{{tool}}', () => tool.name).replace('{{action}}', () => action),
        },
    },
    /** Asked while importing a character or a module. */
    content: {
        lowLevelAccess: { lifetime: 'once', consent: () => language.lowLevelAccessConfirm },
    },
} satisfies PermissionRegistry

export type PluginPermission = keyof (typeof permissionRegistry)['plugin']
