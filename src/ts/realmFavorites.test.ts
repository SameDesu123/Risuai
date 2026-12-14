import { describe, expect, it } from "vitest"
import type { hubType } from "./characterCards"
import {
    addFavoriteRealmCard,
    filterFavoriteRealmCards,
    isRealmCardFavorited,
    removeFavoriteRealmCard,
    toFavoriteRealmCard,
    toggleFavoriteRealmCard,
} from "./realmFavorites"

function card(id: string, extra: Partial<hubType> = {}): hubType {
    return {
        id,
        name: `Card ${id}`,
        desc: `Description of ${id}`,
        img: `${id}.png`,
        tags: ["fantasy"],
        download: "10",
        hot: 1,
        license: "",
        type: "normal",
        viewScreen: "none",
        hasLore: false,
        hasEmotion: false,
        hasAsset: false,
        ...extra,
    }
}

describe("RisuRealm favorites", () => {
    it("matches favorites by ID", () => {
        const favorites = [toFavoriteRealmCard(card("a"), 1)]

        expect(isRealmCardFavorited(favorites, "a")).toBe(true)
        expect(isRealmCardFavorited(favorites, "b")).toBe(false)
        expect(isRealmCardFavorited(favorites)).toBe(false)
    })

    it("keeps only the fields the Realm UI shows", () => {
        const fromServer = { ...card("a", { creator: "creator-1", authorname: "Author" }), hidden: true, extra: "x" }
        const favorite = toFavoriteRealmCard(fromServer, 42)

        expect(favorite).toEqual({ ...card("a", { creator: "creator-1", authorname: "Author" }), favoritedAt: 42 })
        expect("hidden" in favorite).toBe(false)
        expect("extra" in favorite).toBe(false)
        expect("original" in favorite).toBe(false)
    })

    it("does not share the tag list with the card it was made from", () => {
        const source = card("a")
        const favorite = toFavoriteRealmCard(source, 1)
        source.tags.push("changed")

        expect(favorite.tags).toEqual(["fantasy"])
    })

    it("adds the newest favorite first and never twice", () => {
        const first = addFavoriteRealmCard([], card("a"), 1)
        const second = addFavoriteRealmCard(first, card("b"), 2)
        const duplicate = addFavoriteRealmCard(second, card("a", { name: "Renamed" }), 3)

        expect(second.map((favorite) => favorite.id)).toEqual(["b", "a"])
        expect(duplicate).toBe(second)
    })

    it("ignores a card without an ID", () => {
        const favorites = [toFavoriteRealmCard(card("a"), 1)]

        expect(addFavoriteRealmCard(favorites, card(""), 2)).toBe(favorites)
    })

    it("removes a favorite by ID", () => {
        const favorites = addFavoriteRealmCard(addFavoriteRealmCard([], card("a"), 1), card("b"), 2)

        expect(removeFavoriteRealmCard(favorites, "a").map((favorite) => favorite.id)).toEqual(["b"])
    })

    it("toggles a favorite on and off", () => {
        const on = toggleFavoriteRealmCard([], card("a"), 1)
        const off = toggleFavoriteRealmCard(on, card("a"), 2)

        expect(on.map((favorite) => favorite.id)).toEqual(["a"])
        expect(off).toEqual([])
    })

    it("hides favorites from blocked creators and searches name, author and tags", () => {
        const favorites = [
            toFavoriteRealmCard(card("a", { name: "Dragon Knight", creator: "creator-1" }), 3),
            toFavoriteRealmCard(card("b", { name: "Cafe Owner", authorname: "Mira", tags: ["slice of life"] }), 2),
            toFavoriteRealmCard(card("c", { name: "Space Pilot", creator: "creator-2", tags: ["sci-fi"] }), 1),
        ]
        const blocked = [{ id: "creator-2", name: "Creator Two" }]
        const ids = (list: { id: string }[]) => list.map((favorite) => favorite.id)

        expect(ids(filterFavoriteRealmCards(favorites, blocked))).toEqual(["a", "b"])
        expect(ids(filterFavoriteRealmCards(favorites, blocked, "  dragon "))).toEqual(["a"])
        expect(ids(filterFavoriteRealmCards(favorites, blocked, "mira"))).toEqual(["b"])
        expect(ids(filterFavoriteRealmCards(favorites, blocked, "SLICE"))).toEqual(["b"])
        expect(ids(filterFavoriteRealmCards(favorites, blocked, "sci-fi"))).toEqual([])
        expect(ids(filterFavoriteRealmCards(favorites, [], "sci-fi"))).toEqual(["c"])
    })
})
