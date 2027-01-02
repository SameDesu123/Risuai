import { isActiveGrant } from './pluginPermissionDuration'
import { permissionSessionCache } from './pluginPermissionStore'

// Each running plugin has its own ownership set. Looking up or moving an
// existing node never transfers ownership, even between plugins.
export class PluginDom {
    private scriptHash?: string
    private owned?: WeakSet<Node>
    private timer?: ReturnType<typeof setTimeout>
    private unsubscribe?: () => void
    private disposed = false

    bind(scriptHash: string) {
        if (!this.disposed) this.scriptHash = scriptHash
    }

    canAccess() {
        return this.scriptHash !== undefined && isActiveGrant(permissionSessionCache.get(this.scriptHash, 'mainDom'))
    }

    alreadyRemoved(node: Node) {
        return this.owned?.has(node) && !node.isConnected && !this.canAccess()
    }

    trackText(element: HTMLElement) {
        // Text edits on an existing app control are not a plugin UI to detach.
        if (this.owned?.has(element)) element.childNodes.forEach(node => this.track(node))
    }

    track(node: Node) {
        if (!this.canAccess()) throw new Error('Plugin mainDom permission expired')
        if (!this.owned) {
            this.owned = new WeakSet()
            this.unsubscribe = permissionSessionCache.onChange(this.scriptHash, 'mainDom', this.checkExpiry)
            this.checkExpiry()
        }
        this.owned.add(node)
        if (!node.hasChildNodes()) return
        const walker = document.createTreeWalker(node)
        while (walker.nextNode()) this.owned.add(walker.currentNode)
    }

    private checkExpiry = () => {
        clearTimeout(this.timer)
        const grant = permissionSessionCache.get(this.scriptHash, 'mainDom')
        if (!isActiveGrant(grant)) {
            this.removeOwnedNodes()
        } else if (typeof grant === 'number') {
            // Long grants can exceed the maximum timeout. Always recheck the
            // current deadline, including after a change in settings.
            this.timer = setTimeout(this.checkExpiry, Math.min(grant - Date.now(), 2_147_483_647))
        }
    }

    private removeOwnedNodes() {
        if (!this.owned) return
        // Walk only at cleanup, so detached nodes can be garbage collected
        // without maintaining a live observer or a strong list of handles.
        const walker = document.createTreeWalker(document)
        const nodes: Node[] = []
        while (walker.nextNode()) {
            if (this.owned.has(walker.currentNode)) nodes.push(walker.currentNode)
        }
        // Process children first. Unwrap any remaining app or other plugin
        // content before removing the plugin's container.
        for (const node of nodes.reverse()) {
            const parent = node.parentNode
            if (!parent) continue
            for (const child of Array.from(node.childNodes)) parent.insertBefore(child, node)
            parent.removeChild(node)
        }
    }

    dispose() {
        this.disposed = true
        this.scriptHash = undefined
        clearTimeout(this.timer)
        this.unsubscribe?.()
        this.removeOwnedNodes()
    }
}
