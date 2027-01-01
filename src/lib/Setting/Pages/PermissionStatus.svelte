<script lang="ts">
    import { language } from 'src/lang'
    import type { PluginPermissionDecision } from 'src/ts/plugins/apiV3/pluginPermissionDuration'

    let { decision }: { decision: PluginPermissionDecision } = $props()
    const labels = language.pluginPermissions
    let now = $state(Date.now())

    // Only schedule a display update while settings are open. Long grants
    // can exceed the browser's maximum setTimeout delay.
    $effect(() => {
        if (typeof decision !== 'number' || decision <= now) return
        const timer = setTimeout(() => now = Date.now(), Math.min(decision - Date.now(), 2_147_483_647))
        return () => clearTimeout(timer)
    })
</script>

{#if decision === false}
    {labels.denied}
{:else if decision === 'reload'}
    {labels.untilReload}
{:else if decision === 'always'}
    {labels.allowed}
{:else if decision <= now}
    {labels.expired}
{:else}
    {labels.until.replace('{}', new Date(decision).toLocaleString())}
{/if}
