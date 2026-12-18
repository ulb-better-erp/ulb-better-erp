// German UI texts of `connections` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Anbindungen',
    intro: 'Die externen Systeme, mit denen die Plattform Daten austauscht, und bis zu welcher Vertraulichkeitsklasse jede Anbindung freigegeben ist. Daten eines Dienstes gehen nie über eine Anbindung, deren Freigabe unter seiner Datenklasse liegt; Grafana liest zudem nur verknüpfte Dienste.',
    cleared: 'Freigegeben bis {class}',
    requestedByYou: 'Anhebung auf {class} von Ihnen beantragt',
    requestedByOther: 'Anhebung auf {class} wartet auf eine zweite Person',
    newClass: 'Freigabe für {kind}',
    classOption: 'Bis {class}',
    change: 'Ändern',
    changeFor: 'Freigabe von {kind} ändern',
    changed: 'Freigabe von {kind} ist jetzt bis {class}.',
    requested: 'Die Anhebung von {kind} auf {class} ist beantragt und wartet auf eine zweite Person.',
    links: 'Verknüpfte Dienste',
    noLinks: 'Noch kein Dienst ist mit dieser Anbindung verknüpft.',
    linked: 'verknüpft',
    suspended: 'ausgesetzt',
    dataClass: 'Datenklasse {class}',
    service: 'Dienst (Referenz, z. B. system:default/opac)',
    link: 'Verknüpfen',
    linkFor: 'Dienst mit {kind} verknüpfen',
    unlink: 'Lösen',
    unlinkOne: 'Verknüpfung von {service} mit {kind} lösen',
    failed: 'Das hat nicht geklappt: {message}',
};

export default texts;

declare module '../texts' {
    interface Texts {
        connections: typeof texts;
    }
}
