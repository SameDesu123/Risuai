<script lang="ts">
    import { onMount } from 'svelte'
    import { ShieldCheckIcon } from '@lucide/svelte'
    import { language } from 'src/lang'
    import { permissionDurations, type PermissionDuration } from 'src/ts/plugins/apiV3/pluginPermissionDuration'
    import Button from '../UI/GUI/Button.svelte'

    let { message, answer }: {
        message: string
        answer: (choice: PermissionDuration | false) => void
    } = $props()

    const labels = language.pluginPermissions
    const id = $props.id()
    let dialog: HTMLDialogElement
    let heading: HTMLHeadingElement
    let select: HTMLSelectElement
    let canAllow = $state(false)

    function allow() {
        const duration = permissionDurations.find(option => option === select.value)
        if (canAllow && duration) answer(duration)
    }

    onMount(() => {
        select.value = 'thirtyDays'
        dialog.showModal()
        // Keystrokes meant for the chat must not change the duration by type-ahead.
        heading.focus()
        // A double click on the previous dialog must not approve the next one.
        const timer = setTimeout(() => canAllow = true, 500)
        return () => clearTimeout(timer)
    })
</script>

<dialog
    bind:this={dialog}
    data-risu-permission-prompt
    aria-labelledby={id}
    aria-describedby={id + '-description'}
    onkeydown={event => event.stopPropagation()}
    onkeyup={event => event.stopPropagation()}
    onclose={() => answer(false)}
    class="m-auto max-h-[90dvh] w-[calc(100%-2rem)] max-w-lg overflow-y-auto overscroll-contain rounded-md border border-darkborderc bg-darkbg p-5 text-textcolor shadow-lg backdrop:bg-black/50"
>
    <h2 {id} bind:this={heading} tabindex="-1" class="flex items-center gap-2 text-lg font-bold">
        <ShieldCheckIcon size={22} class="shrink-0" />
        {labels.request}
    </h2>
    <p id={id + '-description'} class="mt-3 wrap-anywhere [&:lang(ko)]:break-keep">{message}</p>
    <label class="mt-5 block">
        <span class="mb-1 block text-sm font-medium">{labels.duration}</span>
        <select
            bind:this={select}
            class="w-full rounded-control border border-darkborderc bg-bgcolor px-3 py-2 text-textcolor focus:outline-2 focus:outline-selected"
        >
            {#each permissionDurations as option}
                <option value={option}>{labels.durations[option]}</option>
            {/each}
        </select>
    </label>
    <div class="mt-5 flex flex-wrap justify-end gap-2">
        <Button styled="outlined" onclick={() => answer(false)}>{labels.deny}</Button>
        <Button disabled={!canAllow} onclick={allow}>{labels.allow}</Button>
    </div>
</dialog>
