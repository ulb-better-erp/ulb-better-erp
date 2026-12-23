// German UI texts of `portal` (UX-06): the slim page of stakeholders and product owners (STK-02, STK-05).
const texts = {
    title: 'Meine Anforderungen',
    intro: 'Ihre Anforderungen und wie weit jeder Abschnitt ist. Tickets, Boards und Work Items gehören dem Team.',
    empty: 'Sie haben noch keine Anforderung eingereicht und sind bei keiner als Stakeholder oder Product Owner genannt.',
    list: 'Ihre Anforderungen',
    open: '{ref} „{title}“ öffnen',
    sections: 'Abschnitte von {ref}',
    section: 'Abschnitt {key} {heading}',
    stage: 'Stand: {stage}',
    place: 'Zu sehen auf {name}',
};
export default texts;

declare module '../texts' {
    interface Texts {
        portal: typeof texts;
    }
}
