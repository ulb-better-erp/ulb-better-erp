// German UI texts of `demo` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    switchTitle: 'Demo: Ansicht als',
    switchTo: 'Wechseln zu {name}',
    quickTitle: 'Demo-Konten',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        demo: typeof texts;
    }
}
