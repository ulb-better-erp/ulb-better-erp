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
} as const;

export default texts;

declare module '../texts' {
    interface Texts {
        metrics: typeof texts;
    }
}
