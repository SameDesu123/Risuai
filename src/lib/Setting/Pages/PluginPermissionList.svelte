<script lang="ts">
    import { language } from 'src/lang'
    import Button from 'src/lib/UI/GUI/Button.svelte'
    import { pluginPermissions } from 'src/ts/plugins/apiV3/pluginPermissions'
    import { loadPlugins, type RisuPlugin } from 'src/ts/plugins/plugins.svelte'

    interface Props {
        plugin: RisuPlugin
    }

    let { plugin }: Props = $props()

    const permissions = $derived(pluginPermissions(plugin))
    const readDecided = async () =>
        (await permissions.list()).filter(({ status }) => status === 'granted' || status === 'denied')
    let decided = $derived(readDecided())

    // Reloads the plugins, since one may still be using what it was allowed to do.
    const change = async (update: Promise<void>) => {
        await update
        decided = readDecided()
        await loadPlugins()
    }
</script>

<div class="flex flex-col gap-2 mt-2 p-3 risu-plugin-permissions">
    <span>{language.permission.pluginPermissions}</span>
    {#await decided then entries}
        {#each entries as { permission, status } (permission)}
            <div class="flex items-center gap-2">
                <div class="flex flex-col grow">
                    <span class="text-sm">{language.permission.plugin[permission]}</span>
                    <span class="text-xs text-textcolor2">
                        {status === 'granted' ? language.permission.granted : language.permission.denied}
                    </span>
                </div>
                {#if status === 'granted'}
                    <Button size="sm" styled="outlined" onclick={() => change(permissions.revoke(permission))}>
                        {language.permission.revoke}
                    </Button>
                {:else}
                    <Button size="sm" styled="outlined" onclick={() => change(permissions.reset(permission))}>
                        {language.permission.askAgain}
                    </Button>
                {/if}
            </div>
        {:else}
            <span class="text-sm text-textcolor2">{language.permission.noneDecided}</span>
        {/each}
    {/await}
</div>
