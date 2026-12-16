// German UI texts of `approvals` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Freigaben',
    methodRaci: 'Methode RACI',
    methodDaci: 'Methode DACI',
    approved: 'freigegeben',
    pending: 'Freigabe offen',
    approve: 'Freigeben',
    failed: 'Freigabe nicht möglich: {message}',
    by: 'Freigegeben von {person} am {at}',
    unnamed: '{count} weitere Personen',
    unnamedOne: 'eine weitere Person',
    somePerson: 'eine Person',
    unknownUser: 'gelöschtes Konto',
    hiddenRole: 'eine Rolle',
    part: {
        raci: {
            do: 'Verantwortlich',
            approve: 'Rechenschaftspflichtig',
            consult: 'Konsultiert',
            inform: 'Informiert',
        },
        daci: {
            do: 'Treiber',
            approve: 'Entscheider',
            consult: 'Mitwirkende',
            inform: 'Informiert',
        },
    },
    state: {
        approved: 'hat freigegeben',
        open: 'kann freigeben',
        done: 'Freigabe liegt schon vor',
        wrote: 'hat mitgeschrieben, gibt nicht frei',
        involved: 'beteiligt',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        approvals: typeof texts;
    }
}
