// German UI texts of `services` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Servicekatalog',
    intro: 'Die internen Dienste der ULB nach dem Kerndatensatz Service. Das Service Register entsteht aus den Serviceentwürfen.',
    list: 'Service Register',
    empty: 'Noch keine Services, die Sie sehen dürfen.',
    open: '{name} öffnen',
    phase: 'Phase {phase}',
    status: 'Status {status}',
    unit: 'Betreut von {unit}',
    visibility: 'Sichtbarkeit {visibility}',
    new: 'Neuer Serviceentwurf',
    newUnit: 'Betreuendes Team',
    newName: 'Bezeichnung',
    newShort: 'Servicebeschreibung (kurz)',
    newSave: 'Entwurf anlegen',
    saving: 'Wird gespeichert …',
    failed: 'Nicht gespeichert: {message}',
    none: 'keine Angabe',
    headline: '{code} · {segment} · Phase {phase} · Status {status} · betreut von {unit}',
    ready: 'Alles ausgefüllt, was Entscheidungspunkt {point} verlangt.',
    gaps: 'Für Entscheidungspunkt {point} fehlt noch:',
    gap: '{element} {label}',
    edit: 'Kerndatensatz bearbeiten',
    save: 'Speichern',
    phases: {
        idea: 'Idee',
        concretise: 'Konkretisieren',
        design: 'Konzipieren',
        implement: 'Implementieren',
        operate: 'Betreiben',
    },
    working: '{phase}: in Arbeit',
    readyFor: '{phase}: bereit für Entscheidungspunkt {point}',
    noneHere: 'Kein Service',
    decision: 'Entscheidungspunkt {point}',
    inWork: 'Der Entwurf ist in Arbeit. Entscheidungspunkt {point} steht an, sobald er als bereit markiert ist.',
    waiting: 'Entscheidungspunkt {point} steht an. Nach der letzten Freigabe wandert der Entwurf in die nächste Phase.',
    markReady: 'Bereit für Entscheidungspunkt {point}',
    rework: 'Zurück in Arbeit',
    health: 'Kennzahlen',
    healthShow: 'Kennzahlen zeigen',
    healthHide: 'Kennzahlen ausblenden',
    healthNone: 'Für diesen Service sind keine Kennzahlen erfasst.',
    segments: {
        creation: 'Service Creation',
        engineering: 'Service Engineering',
        management: 'Service Management',
    },
    parties: {
        title: 'Wer den Dienst trägt',
        none: 'Noch niemand genannt.',
        party: '{name}: {role}',
        roles: {
            product_owner: 'Product Owner',
            project_lead: 'Projektleitung',
            'expert-1': 'Expertengruppe Entscheidungspunkt 1',
            'expert-2': 'Expertengruppe Entscheidungspunkt 2',
            'expert-3': 'Expertengruppe Entscheidungspunkt 3',
            'expert-4': 'Expertengruppe Entscheidungspunkt 4',
        },
        remove: '{name} nicht mehr als {role} nennen',
        person: 'Person',
        role: 'Rolle',
        add: 'Nennen',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        services: typeof texts;
    }
}
