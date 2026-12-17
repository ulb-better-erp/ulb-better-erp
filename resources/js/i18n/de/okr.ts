// German UI texts of `okr` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Strategie und OKR',
    intro: 'Ziele und Schlüsselergebnisse je Einheit. Die Strategie setzt die Direktion, jede Einheit leitet ihre Ziele und Maßnahmen davon ab; die Einheit darüber gibt sie frei.',
    periods: 'Zeiträume',
    half: '{half}. Halbjahr {year}',
    showPeriod: 'OKR für {label} zeigen',
    none: 'Für diesen Zeitraum gibt es noch keine Ziele, die Sie sehen.',
    noObjectives: 'Noch keine Ziele.',
    release: {
        strategy: 'Strategie, braucht keine Freigabe',
        pending: 'Noch nicht freigegeben',
        released: 'Freigegeben am {date}',
        submit: 'OKR von {unit} freigeben',
    },
    contributesTo: 'Trägt bei zu {target}',
    progress: 'Fortschritt {percent} %',
    keyResults: 'Schlüsselergebnisse von {title}',
    measures: 'Maßnahmen von {title}',
    keyResult: {
        open: '{span}, noch kein Stand',
        reached: '{span}, erreicht {current}',
    },
    objectiveTitle: 'Neues Ziel',
    contribution: 'Trägt bei zu',
    noContribution: 'Eigenes Ziel',
    addObjective: 'Ziel hinzufügen',
    deleteObjective: 'Ziel {reference} löschen',
    resultTitle: 'Schlüsselergebnis',
    resultUnit: 'Einheit',
    baseline: 'Ausgangswert',
    target: 'Zielwert',
    addResult: 'Schlüsselergebnis hinzufügen',
    current: 'Stand von {title}',
    checkIn: 'Stand speichern',
    deleteResult: 'Schlüsselergebnis {title} löschen',
    measureTitle: 'Neue Maßnahme',
    addMeasure: 'Maßnahme hinzufügen',
    deleteMeasure: 'Maßnahme {title} löschen',
    noWriteRight: 'Nur die Leitung der Einheit oder darüber schreibt die OKR.',
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        okr: typeof texts;
    }
}
