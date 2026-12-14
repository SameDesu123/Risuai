import type { hubType } from "./characterCards"
import type { BlockedRealmCreator, FavoriteRealmCard } from "./storage/database.svelte"
import { filterBlockedRealmCards } from "./realmBlocking"

export function isRealmCardFavorited(favorites: FavoriteRealmCard[], id?: string): boolean {
    return !!id && favorites.some((favorite) => favorite.id === id)
}

// Only the fields the Realm list and pop-up show are kept, so the favorites list can be drawn
// without asking the server, and whatever else the server sends does not end up in the save file.
export function toFavoriteRealmCard(card: hubType, favoritedAt: number): FavoriteRealmCard {
    const favorite: FavoriteRealmCard = {
        id: card.id,
        name: card.name,
        desc: card.desc,
        img: card.img,
        tags: [...(card.tags ?? [])],
        download: card.download,
        hot: card.hot,
        license: card.license,
        type: card.type,
        viewScreen: card.viewScreen,
        hasLore: card.hasLore,
        hasEmotion: card.hasEmotion,
        hasAsset: card.hasAsset,
        favoritedAt,
    }
    if (card.creator !== undefined) favorite.creator = card.creator
    if (card.creatorName !== undefined) favorite.creatorName = card.creatorName
    if (card.authorname !== undefined) favorite.authorname = card.authorname
    if (card.original !== undefined) favorite.original = card.original
    return favorite
}

// Newest first, as the favorites list shows them
export function addFavoriteRealmCard(
    favorites: FavoriteRealmCard[],
    card: hubType,
    favoritedAt: number = Date.now(),
): FavoriteRealmCard[] {
    if (!card.id || isRealmCardFavorited(favorites, card.id)) {
        return favorites
    }

    return [toFavoriteRealmCard(card, favoritedAt), ...favorites]
}

export function removeFavoriteRealmCard(favorites: FavoriteRealmCard[], id: string): FavoriteRealmCard[] {
    return favorites.filter((favorite) => favorite.id !== id)
}

export function toggleFavoriteRealmCard(
    favorites: FavoriteRealmCard[],
    card: hubType,
    favoritedAt: number = Date.now(),
): FavoriteRealmCard[] {
    return isRealmCardFavorited(favorites, card.id)
        ? removeFavoriteRealmCard(favorites, card.id)
        : addFavoriteRealmCard(favorites, card, favoritedAt)
}

// The favorites a person can see: blocked creators stay hidden (and come back if unblocked),
// and the search text matches the name, the author or a tag, ignoring case.
export function filterFavoriteRealmCards(
    favorites: FavoriteRealmCard[],
    blockedCreators: BlockedRealmCreator[],
    search: string = '',
): FavoriteRealmCard[] {
    const visible = filterBlockedRealmCards(favorites, blockedCreators)
    const query = search.trim().toLowerCase()
    if (!query) {
        return visible
    }

    return visible.filter((favorite) => [
        favorite.name,
        favorite.authorname,
        favorite.creatorName,
        ...(favorite.tags ?? []),
    ].some((text) => text?.toLowerCase().includes(query)))
}
