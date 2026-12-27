<script lang="ts">
    import { onMount } from 'svelte'
    import { language } from 'src/lang'
    import { DBState } from 'src/ts/stores.svelte'
    import Button from '../UI/GUI/Button.svelte'

    interface Props {
        message: string
        answer: (granted: boolean) => void
    }

    let { message, answer }: Props = $props()

    const titleId = $props.id()
    let dialog: HTMLDialogElement
    let canAllow = $state(false)

    onMount(() => {
        // Modal, so it stays above alerts and plugin windows and blocks clicks to them.
        dialog.showModal()
        // Questions can follow one another in the same spot; a double click must not allow the next one unread.
        const timer = setTimeout(() => {
            canAllow = true
        }, 500)
        return () => clearTimeout(timer)
    })
</script>

<!-- Escape and the back gesture close the dialog without an answer, which counts as a denial. -->
<dialog
    bind:this={dialog}
    aria-labelledby={titleId}
    onclose={() => answer(false)}
    class="m-auto w-full max-w-lg max-h-[90dvh] overflow-y-auto overscroll-contain bg-darkbg text-textcolor border border-darkborderc rounded-md p-6 backdrop:bg-black/50 backdrop:overflow-hidden backdrop:overscroll-contain"
>
    <!-- Focused instead of a button, so a key pressed while typing elsewhere does not answer. -->
    <!-- svelte-ignore a11y_autofocus -->
    <h1 id={titleId} tabindex="-1" autofocus class="text-lg font-bold outline-hidden">
        {language.permission.requestTitle}
    </h1>
    <!-- Korean wraps between words. Chinese has no spaces to wrap at, so it keeps the default. -->
    <p class={['mt-3 wrap-anywhere whitespace-pre-wrap', DBState.db.language === 'ko' && 'break-keep']}>{message}</p>
    <div class="mt-6 flex justify-end gap-2">
        <Button styled="outlined" onclick={() => answer(false)}>{language.permission.deny}</Button>
        <Button disabled={!canAllow} onclick={() => answer(true)}>{language.permission.allow}</Button>
    </div>
</dialog>
