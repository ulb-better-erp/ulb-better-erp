// German UI texts of `search` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Suche',
    prompt: 'Geben Sie oben einen Suchbegriff ein.',
    noHits: 'Keine Treffer für „{query}“.',
    hits: 'Treffer für „{query}“',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        search: typeof texts;
    }
}
