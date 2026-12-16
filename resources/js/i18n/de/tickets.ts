// German UI texts of `tickets` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    portalTitle: 'Anfragen',
    portalIntro: 'Hier schreiben Sie eine Anfrage an ein Serviceteam und sehen Ihre bisherigen Anfragen.',
    desks: 'Anlaufstellen',
    noDesks: 'Gerade nimmt keine Anlaufstelle Anfragen an.',
    chooseDesk: 'Anfrage an {desk} schreiben',
    newRequest: 'Neue Anfrage an {desk}',
    subject: 'Betreff',
    body: 'Ihr Anliegen',
    send: 'Anfrage senden',
    mine: 'Meine Anfragen',
    noMine: 'Sie haben noch keine Anfrage geschrieben.',
    queueTitle: 'Tickets – {space}',
    noTickets: 'Noch keine Tickets.',
    desk: 'Anlaufstelle',
    deskName: 'Name für Anfragende',
    deskOpen: 'Nimmt Anfragen an',
    deskSave: 'Anlaufstelle speichern',
    deskClosed: 'Die Anlaufstelle nimmt keine Anfragen an.',
    deskIsOpen: 'Die Anlaufstelle „{name}“ nimmt Anfragen an.',
    deskNone: 'Dieser Raum hat noch keine Anlaufstelle.',
    open: '{ref} öffnen',
    requester: 'Anfragende Person',
    unknownRequester: 'unbekannt',
    status: 'Status',
    statusNew: 'neu',
    channelPortal: 'Portal',
    channelMail: 'E-Mail',
    createdAt: 'Eingegangen am {at}',
    teamSide: 'Serviceteam',
    reply: 'Antwort',
    sendReply: 'Antwort senden',
    failed: 'Das hat nicht geklappt: {message}',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        tickets: typeof texts;
    }
}
