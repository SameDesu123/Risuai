<script lang="ts">
    import { untrack } from "svelte";
    import { downloadRisuHub, getRisuHub, hubAdditionalHTML, type hubType } from "src/ts/characterCards";
    import { ArrowLeft, ArrowRight, HeartIcon, MenuIcon, SearchIcon, XIcon } from "@lucide/svelte";
    import { alertInput } from "src/ts/alert";
    import { language } from "src/lang";
    import RisuHubIcon from "./RealmHubIcon.svelte";
    import RisuHubIconSkeleton from "./RealmHubIconSkeleton.svelte";
    import RealmBannerSkeleton from "./RealmBannerSkeleton.svelte";
    import { DBState, MobileGUI, RealmInitialOpenChar } from "src/ts/stores.svelte";
    import RealmPopUp from "./RealmPopUp.svelte";
    import RealmBlockedCreators from "./RealmBlockedCreators.svelte";
    import { filterFavoriteRealmCards } from "src/ts/realmFavorites";

    interface Props {
        // The default list (recommended, first page, no search), when the caller already asked for it
        initialList?: Promise<hubType[]>
    }

    let { initialList }: Props = $props()

    let openedData:null|hubType = $state(null)

    let charas:hubType[] = $state([])

    let page = $state(0)
    let sort = $state('recommended')

    let search = $state('')
    let menuOpen = $state(false)
    let blockedCreatorsOpen = $state(false)
    let nsfw = $state(false)
    // The favorites view lists the cards saved on this device instead of asking the server;
    // the search text filters it as it is typed
    let showFavorites = $state(false)
    const favoriteCards = $derived(showFavorites ? filterFavoriteRealmCards(
        DBState.db.favoriteRealmCards ?? [],
        DBState.db.blockedRealmCreators ?? [],
        search,
    ) : [])

    // Placeholder count for the first load: the default (recommended) list has this many cards
    const initialPlaceholderCount = 60
    let loading = $state(true)
    let latestRequest = 0
    // hubAdditionalHTML is a plain variable that getRisuHub fills in, so it is copied after each load
    let additionalHTML = $state(hubAdditionalHTML)

    async function getHub(known?:Promise<hubType[]>){
        const request = ++latestRequest
        loading = true
        let result = known ? await known : []
        if(result.length === 0){
            result = await getRisuHub({
                search: search,
                page: page,
                nsfw: nsfw,
                sort: sort
            })
        }
        // A newer search, sort or page change is already on its way; drop this answer
        if(request !== latestRequest){
            return
        }
        charas = result
        additionalHTML = hubAdditionalHTML
        loading = false
    }

    function changeSort(type:string) {
        if(showFavorites){
            // Leaving the favorites view: the list behind it is already loaded for the sort that is lit
            showFavorites = false
            if(sort === type){
                return
            }
            sort = type
        }else if(sort === type){
            sort = 'recommended'
        }else{
            sort = type
        }
        page = 0
        return getHub()
    }

    getHub(untrack(() => initialList))



    $effect(() => {
        if($RealmInitialOpenChar){
            openedData = $RealmInitialOpenChar
            $RealmInitialOpenChar = null
        }
    })
</script>
<div class="w-full flex justify-center mt-4 mb-2">
    <div class="flex items-stretch w-2xl max-w-full risu-search-bar">
        <input bind:value={search} class="peer focus:border-textcolor transition-colors outline-hidden text-textcolor p-2 min-w-0 border border-r-0 bg-transparent rounded-md rounded-r-none input-text text-xl grow ml-4 border-darkborderc resize-none overflow-y-hidden overflow-x-hidden max-w-full">
            <button
            onclick={() => {
                if(showFavorites){
                    return
                }
                if(sort === 'random' || sort === 'recommended'){
                    sort = ''
                }
                page = 0
                getHub()
            }}
                class="flex justify-center border-y border-darkborderc items-center text-textcolor p-3 peer-focus:border-textcolor hover:bg-blue-500 hover:text-white transition-colors"
        >
            <SearchIcon />
        </button>
        <button
            onclick={(e) => {
                menuOpen = true
            }}
                class="peer-focus:border-textcolor mr-2 flex border-y border-r border-darkborderc justify-center items-center text-textcolor p-3 rounded-r-md hover:bg-blue-500 hover:text-white transition-colors"
        >
            <MenuIcon />
        </button>
    </div>
</div>
{#if $MobileGUI}
<div class="ml-4 flex items-start ">
    <div class="p-2 flex mb-3 overflow-x-auto rounded-lg border-darkborderc border gap-2">
        <button onclick={() => {
            nsfw = !nsfw
            getHub()
        }}>
            {nsfw ? 'NSFW' : 'SFW'}
        </button>
        <div class="h-full border-r border-r-selected"></div>
        <button onclick={() => {
            if(showFavorites){
                showFavorites = false
                return
            }
            switch(sort){
                case '':
                    sort = 'trending'
                    break
                case 'trending':
                    sort = 'downloads'
                    break
                case 'downloads':
                    sort = 'random'
                    break
                default:
                    sort = ''
                    break
            }
            getHub()
        }}>
            {
                sort === 'recommended' ? language.recommended :
                sort === '' ? language.recent : 
                sort === 'trending' ? language.trending :
                sort === 'downloads' ? language.downloads :
                language.random
            }
        </button>
        <div class="h-full border-r border-r-selected"></div>
        <button class="flex items-center gap-1 whitespace-nowrap" class:text-red-500={showFavorites} aria-pressed={showFavorites} onclick={() => {
            showFavorites = !showFavorites
        }}>
            <HeartIcon size={18} fill={showFavorites ? "currentColor" : "none"} />
            {language.realmFavorites}
        </button>
    </div>
</div>
{:else}
    <div class="w-full p-1 flex mb-3 overflow-x-auto sm:justify-center risu-filter-chips">
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex justify-center items-center hover:bg-selected transition-shadow" class:ring-3={nsfw} onclick={() => {
            nsfw = !nsfw
            getHub()
        }}>
            NSFW
        </button>
        <div class="ml-2 mr-2 h-full border-r border-r-selected"></div>
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex justify-center items-center hover:bg-selected transition-shadow" class:ring-3={!showFavorites && sort === ''} onclick={() => {
            changeSort('')
        }}>
            {language.recent}
        </button>
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex justify-center items-center hover:bg-selected transition-shadow" class:ring-3={!showFavorites && sort === 'trending'} onclick={() => {
            changeSort('trending')
        }}>
            {language.trending}
        </button>
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex justify-center items-center hover:bg-selected transition-shadow" class:ring-3={!showFavorites && sort === 'downloads'} onclick={() => {
            changeSort('downloads')
        }}>
            {language.downloads}
        </button>
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex justify-center items-center hover:bg-selected transition-shadow shrink-0" class:ring-3={!showFavorites && sort === 'random'} onclick={() => {
            changeSort('random')
        }}>
            {language.random}
        </button>
        <div class="ml-2 mr-2 h-full border-r border-r-selected"></div>
        <button class="bg-darkbg p-2 rounded-lg ml-2 flex gap-1 justify-center items-center hover:bg-selected transition-shadow whitespace-nowrap shrink-0" class:ring-3={showFavorites} aria-pressed={showFavorites} onclick={() => {
            showFavorites = !showFavorites
        }}>
            <HeartIcon size={18} class="text-red-500" fill={showFavorites ? "currentColor" : "none"} />
            {language.realmFavorites}
        </button>
    </div>
{/if}
{#if showFavorites}
    <!-- The server's banner belongs to its own lists -->
{:else if additionalHTML}
    {@html additionalHTML}
{:else if loading}
    <RealmBannerSkeleton />
{/if}
<div class="w-full flex gap-4 p-2 flex-wrap justify-center" aria-busy={!showFavorites && loading}>
    {#if showFavorites}
        {#each favoriteCards as chara (chara.id)}
            <RisuHubIcon onClick={() =>{openedData = chara}} chara={chara} />
        {:else}
            <p class="text-textcolor2 p-8 text-center">
                {search.trim() ? language.noRealmFavoritesMatch : language.noRealmFavorites}
            </p>
        {/each}
    {:else if loading}
        <!-- Keep the height of the list being replaced so the page controls below stay put -->
        <RisuHubIconSkeleton count={charas.length || initialPlaceholderCount} />
    {:else}
        {#key charas}
            {#each charas as chara}
                <RisuHubIcon onClick={() =>{openedData = chara}} chara={chara} />
            {/each}
        {/key}
    {/if}
</div>
{#if !showFavorites && sort !== 'random' && sort !== 'recommended'}
    <div class="w-full flex justify-center">
        <div class="flex">
            <button class="bg-darkbg h-14 w-14 min-w-14 rounded-lg flex justify-center items-center hover:ring-3 transition-shadow" onclick={() => {
                if(page > 0){
                    page -= 1
                    getHub()
                }
            }}>
                <ArrowLeft />
            </button>
            <button class="bg-darkbg h-14 w-14 min-w-14 rounded-lg ml-2 flex justify-center items-center transition-shadow">
                <span>{page + 1}</span>
            </button>
            <button class="bg-darkbg h-14 w-14 min-w-14 rounded-lg ml-2 flex justify-center items-center hover:ring-3 transition-shadow" onclick={() => {
                page += 1
                getHub()
            }}>
                <ArrowRight />
            </button>
        </div>
    </div>
{/if}

{#if openedData}
    <RealmPopUp bind:openedData={openedData} onBlock={(creatorId) => {
        charas = charas.filter((card) => card.creator !== creatorId)
    }} />
{/if}

{#if blockedCreatorsOpen}
    <RealmBlockedCreators onClose={() => {
        blockedCreatorsOpen = false
    }} onUnblock={getHub} />
{/if}


{#if menuOpen}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="top-0 left-0 z-50 fixed w-full h-full bg-black/50 flex justify-center items-center" role="button" tabindex="0" onclick={() => {
        menuOpen = false
    }}>
        <div class="max-w-full bg-darkbg rounded-md flex flex-col gap-4 overflow-y-auto p-4">
            <h1 class="font-bold text-2xl w-full">
                <span>
                    Menu
                </span>
                <button class="float-right text-textcolor2 hover:text-green-500" onclick={() => {menuOpen = false}}>
                    <XIcon />
                </button>
            </h1>
            <div class=" mt-2 w-full border-t-2 border-t-bgcolor"></div>
            <button class="w-full hover:bg-selected p-4" onclick={(e) => {
                e.stopPropagation()
                menuOpen = false
                blockedCreatorsOpen = true
            }}>{language.manageBlockedRealmCreators}</button>
            <button class="w-full hover:bg-selected p-4" onclick={(async (e) => {
                e.stopPropagation()
                menuOpen = false
                const input = await alertInput('Input URL or ID')
                if(input.startsWith("http")){
                    const url = new URL(input)
                    const id = url.searchParams.get("realm") ?? url.searchParams.get("code") ?? input.split("/").at(-1)
                    if(id){
                        downloadRisuHub(id)
                        return
                    }
                }
                const id = input.split("?").at(-1)
                downloadRisuHub(id)

            })}>Import Character from URL or ID</button>
        </div>
    </div>
{/if}
