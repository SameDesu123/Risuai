/**
 * One place to ask for consent.
 *
 *     await permissions.for({ kind: 'mcp', id: tool, name: tool }).request('modify', action)
 *     await pluginPermissions(plugin).request('db')
 *     await systemPermissions.request('notifications')
 *
 * `request` resolves to a boolean and asks only when it has to; `status` never asks.
 * How long a grant lasts and what the user is asked are declared in `registry.ts`.
 */
import { PermissionBroker } from './broker'
import { promptForPermission } from './prompt'
import { permissionRegistry } from './registry'
import { devicePermissionStore } from './store'

export const permissions = new PermissionBroker({
    registry: permissionRegistry,
    store: devicePermissionStore,
    prompt: promptForPermission,
})

export { systemPermissions } from './system'
export type { PluginPermission } from './registry'
export type { PermissionStatus } from './broker'
