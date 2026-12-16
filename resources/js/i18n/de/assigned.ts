// German UI texts of `assigned` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Mir zugewiesen',
    empty: 'Ihnen ist gerade nichts zugewiesen.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        assigned: typeof texts;
    }
}
