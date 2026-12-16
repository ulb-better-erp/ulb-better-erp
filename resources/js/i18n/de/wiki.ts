// German UI texts of `wiki` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Wiki – {space}',
    unlinked:
        'Das Team dieses Raums ist noch mit keiner GitLab-Gruppe verbunden. Das Wiki liegt im GitLab-Wiki der Team-Gruppe; die Administration verbindet das Team.',
    storedIn: 'Die Seiten liegen im GitLab-Wiki der Gruppe {group}.',
    openGitLab: 'Wiki in GitLab öffnen',
    empty: 'Noch keine Seiten.',
    pages: 'Seiten',
    state: {
        pending: 'wartet auf GitLab',
        synced: 'in GitLab gespeichert',
        failed: 'von GitLab abgelehnt',
    },
    history: 'In GitLab öffnen (mit Verlauf)',
    openPageGitLab: '{title} in GitLab öffnen',
    edit: '{title} bearbeiten',
    pageTitle: 'Titel',
    content: 'Text (Markdown)',
    save: 'Änderungen speichern',
    create: 'Seite anlegen',
    newPage: 'Neue Seite',
    saved: 'Gespeichert. Die Änderung geht jetzt an GitLab.',
    waiting: 'Die Seite geht gerade an GitLab. Bearbeiten lässt sie sich, sobald GitLab sie hat.',
    conflict:
        'Die Seite wurde inzwischen geändert oder ist noch nicht in GitLab. Bitte die Seite neu laden und die Änderung wiederholen.',
    failed: 'Das hat nicht geklappt: {message}',
    items: 'Arbeitspakete',
    itemsOff: 'Arbeitspakete sind in diesem Raum ausgeschaltet.',
    noItems: 'Noch mit keinem Arbeitspaket verknüpft.',
    itemFiles: 'Dateien von {item}',
    linkItem: 'Arbeitspaket verknüpfen',
    linkSubmit: 'Verknüpfen',
    unlink: 'Verknüpfung mit {item} lösen',
    files: 'Dateien der Seite',
    filesOff: 'Dateien sind in diesem Raum ausgeschaltet.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        wiki: typeof texts;
    }
}
