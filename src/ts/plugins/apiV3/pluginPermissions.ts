import { hasher } from 'src/ts/parser/parser.svelte'
import { permissions } from 'src/ts/permission'
import type { PermissionSubject } from 'src/ts/permission/broker'
import type { RisuPlugin } from '../plugins.svelte'

type PluginIdentity = Pick<RisuPlugin, 'name' | 'script'>

/**
 * Grants belong to the script itself, so a changed plugin has to ask again.
 * The script is hashed at most once, and only when a permission is first used.
 */
export function createPluginSubject(
    plugin: PluginIdentity,
    hash: (data: Uint8Array) => Promise<string>,
): () => Promise<PermissionSubject<'plugin'>> {
    let subject: Promise<PermissionSubject<'plugin'>> | undefined
    return () => {
        subject ??= hash(new TextEncoder().encode(plugin.script)).then((id) => ({
            kind: 'plugin',
            id,
            name: plugin.name,
        }))
        return subject
    }
}

export const pluginPermissions = (plugin: PluginIdentity) => permissions.for(createPluginSubject(plugin, hasher))
