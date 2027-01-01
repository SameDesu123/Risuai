<script lang="ts">
    import PermissionStatus from './PermissionStatus.svelte'
    import { ChevronRightIcon } from '@lucide/svelte'
    import { language } from 'src/lang'
    import { hasher } from 'src/ts/parser/parser.svelte'
    import { createPluginScriptHashGetter } from 'src/ts/plugins/apiV3/pluginPermissionCache'
    import { listPluginPermissions, readSavedPluginGrants } from 'src/ts/plugins/apiV3/pluginPermissionStore'
    import type { RisuPlugin } from 'src/ts/plugins/plugins.svelte'
    import { DBState } from 'src/ts/stores.svelte'

    const labels = language.pluginPermissions

    async function loadRecords(plugins: RisuPlugin[]) {
        const installed = plugins
            .filter(plugin => plugin.version === '3.0')
            .map(plugin => ({ plugin, getHash: createPluginScriptHashGetter(plugin.script, hasher) }))
        // Avoid encoding all installed scripts in memory at once.
        const records: { plugin: RisuPlugin, hash: string }[] = []
        for (const { plugin, getHash } of installed) {
            records.push({ plugin, hash: await getHash() })
        }
        const grants = records.length ? await readSavedPluginGrants() : new Map<string, unknown>()
        return { records, grants }
    }

    const result = $derived(loadRecords(DBState.db.plugins ?? []))
</script>

<h2 class="my-2 text-2xl font-bold">{labels.title}</h2>
<h3 class="mt-2 text-lg font-semibold">{labels.plugins}</h3>
<p class="mt-1 mb-4 text-sm text-textcolor2">{labels.description}</p>

{#await result}
    <p role="status" class="text-sm text-textcolor2">{language.loading}</p>
{:then data}
    {@const groups = data.records.map(({ plugin, hash }) => ({
        plugin,
        entries: listPluginPermissions(plugin.name, hash, data.grants),
    })).filter(group => group.entries.length)}
    <div class="flex flex-col gap-2">
        {#each groups as { plugin, entries } (plugin.name)}
            <details class="group rounded-md border border-darkborderc risu-panel">
                <summary class="flex cursor-pointer items-center gap-2 p-3 rounded-md hover:bg-textcolor/5">
                    <ChevronRightIcon size={18} class="shrink-0 text-textcolor2 group-open:rotate-90" />
                    <span class="min-w-0 grow wrap-anywhere">
                        <bdi class="font-semibold">{plugin.displayName || plugin.name}</bdi>
                        {#if plugin.displayName && plugin.displayName !== plugin.name}
                            <bdi class="block text-xs text-textcolor2">{plugin.name}</bdi>
                        {/if}
                    </span>
                    {#if !plugin.enabled}
                        <span class="text-xs text-textcolor2">{language.disabled}</span>
                    {/if}
                    <span class="rounded-full bg-textcolor/10 px-2 py-0.5 text-xs">{entries.length}</span>
                </summary>
                <dl class="px-3">
                    {#each entries as { permission, decision } (permission)}
                        <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1 border-t border-darkborderc py-2 text-sm">
                            <dt>{labels.names[permission]}</dt>
                            <dd class="text-xs text-textcolor2"><PermissionStatus {decision} /></dd>
                        </div>
                    {/each}
                </dl>
            </details>
        {:else}
            <p class="rounded-md bg-darkbg p-4 text-sm text-textcolor2">{labels.empty}</p>
        {/each}
    </div>
{:catch}
    <p role="alert" class="text-sm text-draculared">{labels.error}</p>
{/await}
