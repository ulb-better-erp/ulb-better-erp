// German UI texts of `okr` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Strategie und OKR',
    intro: 'Ziele und Schlüsselergebnisse je Einheit. Die Strategie setzt die Direktion, jede Einheit leitet ihre Ziele und Maßnahmen davon ab; die Einheit darüber gibt sie frei.',
    periods: 'Zeiträume',
    half: '{half}. Halbjahr {year}',
    showPeriod: {
        objectives: 'OKR für {label} zeigen',
        report: 'Check-in-Bericht für {label} zeigen',
        roadmap: 'Roadmap für {label} zeigen',
    },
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
    views: 'Ansichten',
    view: {
        objectives: 'Ziele',
        report: 'Check-in-Bericht',
        roadmap: 'Maßnahmen und Roadmap',
    },
    note: 'Notiz zum Check-in von {title}',
    checkInNote: 'Notiz',
    objectiveColumn: 'Ziel',
    stateColumn: 'Stand',
    checkInColumn: 'Letzter Check-in',
    quarter: 'Geplant für',
    unplanned: 'Ohne Quartal',
    items: {
        none: 'Keine Work Items',
        counts: '{total} Work Items: {open} offen, {done} erledigt',
        field: 'Work Items von {title}',
        save: 'Work Items speichern',
        example: 'WI-12, WI-13',
    },
    report: {
        intro: 'Der zentrale Check-in-Bericht: je Schlüsselergebnis der letzte Stand des Teams, die Änderung seit dem Check-in davor und die Notiz. Ein Check-in, der älter als 14 Tage ist, ist markiert.',
        never: 'Noch kein Check-in',
        first: 'Erster Check-in am {date}',
        changed: 'Check-in am {date}, Änderung {change}',
        stale: 'Check-in fällig',
        count: '{count} Check-ins',
        due: '{count} von {total} Schlüsselergebnissen brauchen einen Check-in.',
        none: 'Für diesen Zeitraum gibt es keine Schlüsselergebnisse, die Sie sehen.',
    },
    roadmap: {
        intro: 'Die Maßnahmen je Einheit nach Quartal. Work Items erscheinen nur als Zahl; die Arbeit selbst steht auf den Boards der Teams.',
        none: 'Für diesen Zeitraum gibt es keine Maßnahmen, die Sie sehen.',
        unit: 'Maßnahmen von {unit}',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        okr: typeof texts;
    }
}
