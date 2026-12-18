// German UI texts of `metrics` (UX-06); `resources/js/i18n/de.ts` joins every file of this folder.
const texts = {
    title: 'Kennzahlen',
    intro: 'Je Service in Klartext, aus den Bereitstellungen und Störungen in GitLab der letzten {days} Tage. Zum Lernen im Team, nicht zum Vergleich zwischen Teams.',
    services: 'Services',
    none: 'Für Sie sind keine Kennzahlen freigegeben. Kennzahlen sieht die Leitung des Teams, dem ein Service im Software-Katalog gehört.',
    open: 'Kennzahlen von {title} zeigen',
    team: 'Team {team}',
    delivery: 'Lieferung (DORA)',
    noData: 'Noch keine Daten',
    frequency: {
        title: 'Bereitstellungen',
        basis: 'in den letzten {days} Tagen {count} Bereitstellungen in Produktion',
    },
    leadTime: {
        title: 'Durchlaufzeit für Änderungen',
        basis: 'Median vom Merge bis Produktion, über {count} Merge Requests',
    },
    changeFailure: {
        title: 'Fehlerquote bei Änderungen',
        value: '{percent} %',
        basis: '{incidents} Störungen auf {deployments} Bereitstellungen',
    },
    restore: {
        title: 'Wiederherstellung',
        basis: 'Median, bis eine Störung behoben war, über {count} Störungen',
    },
    cadence: {
        daily: 'täglich',
        perDay: 'etwa {count}-mal am Tag',
        weekly: 'etwa einmal pro Woche',
        perWeek: 'etwa {count}-mal pro Woche',
        monthly: 'etwa einmal im Monat',
        perMonth: 'etwa {count}-mal im Monat',
        rarely: 'seltener als einmal im Monat',
    },
    span: {
        minutes: '{value} Min.',
        hours: '{value} Std.',
        days: '{value} Tage',
    },
    service: 'Service',
    availability: {
        title: 'Verfügbarkeit',
        value: '{value} %',
    },
    responseTime: {
        title: 'Antwortzeit',
    },
    fromGrafana: 'aus Grafana',
    grafanaFailed: 'Grafana zuletzt nicht lesbar: {problem}',
    openGrafana: 'In Grafana öffnen',
    projects: 'Gelesene GitLab-Projekte',
    readFailed: 'Zuletzt nicht lesbar: {problem}',
    notRead: 'Nicht gelesen, weil kein Projekt eines mit GitLab verbundenen Teams: {paths}',
    reports: {
        title: 'Kennzahlen-Berichte',
        intro: 'Berichte je Halbjahr und Jahr. Die Leitung einer Einheit sieht die Kennzahlen jederzeit und gibt den Bericht frei; das Dezernat sieht danach Halbjahres- und Jahresberichte, die Direktion nur Jahresberichte. Niemand sonst kann die Freigabe erzwingen.',
        none: 'Für Sie gibt es keine Kennzahlen-Berichte.',
        unit: 'Berichte von {unit}',
        released: 'Freigegeben am {date}',
        pending: 'Noch nicht freigegeben',
        open: 'Bericht {label} von {unit} öffnen',
        release: 'Bericht {label} freigeben',
        level: {
            head: 'Sie leiten diese Einheit.',
            above: 'Sie sehen freigegebene Halbjahres- und Jahresberichte.',
            top: 'Sie sehen freigegebene Jahresberichte.',
        },
        report: 'Bericht {label}: {unit}',
        asOf: 'Freigegeben am {date}; die Kennzahlen zeigen den Stand dieses Tages.',
        back: 'Zu allen Berichten',
        noServices: 'Dieser Bericht enthält keine Services, die Sie sehen dürfen.',
    },
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        metrics: typeof texts;
    }
}
