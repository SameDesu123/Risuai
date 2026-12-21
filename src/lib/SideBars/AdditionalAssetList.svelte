<script lang="ts">
    import { untrack, type Snippet } from 'svelte';
    import { ChevronLeftIcon, ChevronRightIcon, ChevronsLeftIcon, ChevronsRightIcon, PlusIcon, SearchIcon, TrashIcon, XIcon } from '@lucide/svelte';
    import { language } from 'src/lang';
    import { DBState } from 'src/ts/stores.svelte';
    import { getFileSrc, saveAsset } from 'src/ts/globalApi.svelte';
    import { selectMultipleFile } from 'src/ts/util';
    import TextInput from '../UI/GUI/TextInput.svelte';

    type Asset = [string, string, string]

    interface Props {
        assets: Asset[] | undefined;
        /** When false, adding and removing assets is disabled (e.g. group chats). */
        editable?: boolean;
        /** Called after the asset at `index` has been removed. */
        onRemove?: (index: number) => void;
        /** Extra buttons rendered next to the remove button of each row. */
        rowActions?: Snippet<[Asset]>;
    }

    let {
        assets = $bindable(),
        editable = true,
        onRemove,
        rowActions,
    }: Props = $props();

    const PAGE_SIZE = 50
    const ASSET_EXTENSIONS = ['png', 'webp', 'mp4', 'mp3', 'gif', 'jpeg', 'jpg', 'ttf', 'otf', 'css', 'webm', 'woff', 'woff2', 'svg', 'avif']
    const IMAGE_EXTENSIONS = ['png', 'webp', 'jpeg', 'jpg', 'gif', 'avif', 'svg']

    let query = $state('')
    let page = $state(0)

    // Indices (into `assets`) that match the search query. Names are read untracked so that
    // renaming an asset while a search is active does not make its row vanish mid-typing;
    // the list is rebuilt when the query, the array or its length changes.
    const matched = $derived.by(() => {
        const list = assets
        const length = list?.length ?? 0
        const needle = query.trim().toLowerCase()
        return untrack(() => {
            const result: number[] = []
            for (let i = 0; i < length; i++) {
                if (!needle || (list[i]?.[0] ?? '').toLowerCase().includes(needle)) {
                    result.push(i)
                }
            }
            return result
        })
    })

    const pageCount = $derived(Math.max(1, Math.ceil(matched.length / PAGE_SIZE)))
    const currentPage = $derived(Math.min(Math.max(page, 0), pageCount - 1))
    const visible = $derived(matched.slice(currentPage * PAGE_SIZE, (currentPage + 1) * PAGE_SIZE))

    // Go back to the first page whenever another asset list (another character or module) is shown.
    let lastAssets: Asset[] | undefined = undefined
    $effect.pre(() => {
        const list = assets
        untrack(() => {
            if (lastAssets !== undefined && list !== lastAssets) {
                page = 0
                query = ''
            }
            lastAssets = list
        })
    })

    // Preview sources are only resolved for the rows on the current page.
    let previewSrc: Record<string, string> = $state({})
    const requestedPreviews = new Set<string>()
    $effect(() => {
        if (!DBState.db.useAdditionalAssetsPreview || !assets) {
            return
        }
        for (const index of visible) {
            const path = assets[index]?.[1]
            if (!path || requestedPreviews.has(path)) {
                continue
            }
            requestedPreviews.add(path)
            getFileSrc(path).then((src) => {
                previewSrc[path] = src
            }).catch(() => {
                requestedPreviews.delete(path)
            })
        }
    })

    function getExtension(asset: Asset) {
        return (asset[2] || asset[1]?.split('.').pop() || '').toLowerCase()
    }

    function goToPage(target: number) {
        if (!Number.isFinite(target)) {
            return
        }
        page = Math.min(Math.max(Math.trunc(target), 0), pageCount - 1)
    }

    async function addAssets() {
        if (!editable) {
            return
        }
        const files = await selectMultipleFile(ASSET_EXTENSIONS)
        if (!files) {
            return
        }
        assets ??= []
        const firstNewIndex = assets.length
        for (const file of files) {
            const extension = file.name.split('.').pop().toLowerCase()
            const path = await saveAsset(file.data, '', extension)
            assets.push([file.name, path, extension])
        }
        // New assets are appended, so clear the search and show the page where they begin.
        query = ''
        page = Math.floor(firstNewIndex / PAGE_SIZE)
    }

    function removeAsset(index: number) {
        if (!editable || !assets) {
            return
        }
        assets.splice(index, 1)
        onRemove?.(index)
    }
</script>

{#snippet pager()}
    <div class="flex items-center justify-center gap-1 text-textcolor2 risu-asset-pager">
        <button class="p-1 rounded-sm hover:text-textcolor disabled:opacity-40 disabled:pointer-events-none" disabled={currentPage === 0} onclick={() => goToPage(0)} aria-label="First page">
            <ChevronsLeftIcon size={18} />
        </button>
        <button class="p-1 rounded-sm hover:text-textcolor disabled:opacity-40 disabled:pointer-events-none" disabled={currentPage === 0} onclick={() => goToPage(currentPage - 1)} aria-label="Previous page">
            <ChevronLeftIcon size={18} />
        </button>
        <input
            type="number"
            min="1"
            max={pageCount}
            value={currentPage + 1}
            onchange={(e) => {
                goToPage(Number(e.currentTarget.value) - 1)
                e.currentTarget.value = String(currentPage + 1)
            }}
            class="risu-field w-16 text-center text-sm text-textcolor bg-transparent border border-darkborderc rounded-control py-0.5 focus:border-borderc focus:outline-hidden"
            aria-label="Page"
        />
        <span class="text-sm whitespace-nowrap">/ {pageCount}</span>
        <button class="p-1 rounded-sm hover:text-textcolor disabled:opacity-40 disabled:pointer-events-none" disabled={currentPage >= pageCount - 1} onclick={() => goToPage(currentPage + 1)} aria-label="Next page">
            <ChevronRightIcon size={18} />
        </button>
        <button class="p-1 rounded-sm hover:text-textcolor disabled:opacity-40 disabled:pointer-events-none" disabled={currentPage >= pageCount - 1} onclick={() => goToPage(pageCount - 1)} aria-label="Last page">
            <ChevronsRightIcon size={18} />
        </button>
    </div>
{/snippet}

<div class="w-full max-w-full border border-selected rounded-md p-2 mt-2 risu-panel risu-asset-list">
    <div class="flex items-center gap-2">
        <div class="relative flex-1 min-w-0">
            <SearchIcon size={16} class="absolute left-2 top-1/2 -translate-y-1/2 text-textcolor2 pointer-events-none" />
            <input
                type="text"
                autocomplete="off"
                placeholder={language.searchAssets}
                bind:value={query}
                oninput={() => { page = 0 }}
                class="risu-field w-full text-sm text-textcolor bg-transparent border border-darkborderc rounded-control pl-8 pr-8 py-1 focus:border-borderc focus:ring-2 focus:ring-borderc focus:outline-hidden transition-colors duration-200"
            />
            {#if query}
                <button class="absolute right-2 top-1/2 -translate-y-1/2 text-textcolor2 hover:text-textcolor" onclick={() => { query = ''; page = 0 }} aria-label="Clear search">
                    <XIcon size={16} />
                </button>
            {/if}
        </div>
        <span class="text-xs text-textcolor2 whitespace-nowrap">
            {#if query.trim()}
                {matched.length} / {assets?.length ?? 0}
            {:else}
                {assets?.length ?? 0}
            {/if}
        </span>
    </div>

    {#if pageCount > 1}
        <div class="mt-2">
            {@render pager()}
        </div>
    {/if}

    <table class="contain w-full max-w-full mt-2 asset-table">
        <tbody>
            <tr>
                <th class="font-medium">{language.value}</th>
                <th class="font-medium cursor-pointer w-10">
                    <button class="hover:text-green-500" onclick={addAssets} aria-label="Add assets">
                        <PlusIcon />
                    </button>
                </th>
            </tr>
            {#if !assets || assets.length === 0}
                <tr>
                    <td class="text-textcolor2" colspan="2">{language.noData}</td>
                </tr>
            {:else if visible.length === 0}
                <tr>
                    <td class="text-textcolor2" colspan="2">{language.noMatchingAssets}</td>
                </tr>
            {:else}
                {#each visible as index}
                    {@const asset = assets[index]}
                    {#if asset}
                        {@const extension = getExtension(asset)}
                        {@const src = DBState.db.useAdditionalAssetsPreview ? previewSrc[asset[1]] : undefined}
                        <tr>
                            <td class="font-medium truncate">
                                {#if src}
                                    {#if extension === 'mp4' || extension === 'webm'}
                                        <!-- svelte-ignore a11y_media_has_caption -->
                                        <video controls class="mt-2 px-2 w-full m-1 rounded-md"><source src={src} type={`video/${extension}`}></video>
                                    {:else if extension === 'mp3'}
                                        <audio controls class="mt-2 px-2 w-full h-16 m-1 rounded-md" loop><source src={src} type="audio/mpeg"></audio>
                                    {:else if IMAGE_EXTENSIONS.includes(extension)}
                                        <img src={src} class="w-16 h-16 m-1 rounded-md" alt={asset[0]} loading="lazy"/>
                                    {/if}
                                {/if}
                                <TextInput fullwidth size="sm" marginBottom bind:value={assets[index][0]} placeholder="..." />
                            </td>
                            <th class="font-medium cursor-pointer w-10">
                                <button class="hover:text-blue-500" onclick={() => removeAsset(index)} aria-label="Remove asset">
                                    <TrashIcon />
                                </button>
                                {@render rowActions?.(asset)}
                            </th>
                        </tr>
                    {/if}
                {/each}
            {/if}
        </tbody>
    </table>

    {#if pageCount > 1}
        <div class="mt-2">
            {@render pager()}
        </div>
    {/if}
</div>

<style>
    .asset-table {
        table-layout: fixed;
    }

    .asset-table td {
        overflow: hidden;
        text-overflow: ellipsis;
    }
</style>
