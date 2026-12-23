// Feedback on a service draft (SLC-09.10, SLC-09.11): the product owner asks persons a question with a deadline;
// each answers on the portal; the draft's editors read the answers. Pure helpers; the components are
// Feedback.tsx (service page) and FeedbackQuestions.tsx (portal).

/** One person asked, with their answer once given; no id or name for a person the viewer may not see. */
export interface Answer {
    user_id: number | null;
    name: string | null;
    answer: string | null;
}

/** One question of the draft. */
export interface Request {
    id: number;
    question: string;
    due_on: string;
    open: boolean;
    answers: Answer[];
}

/** The feedback of a draft for its editors and product owner. */
export interface Feedback {
    requests: Request[];
    may_ask: boolean;
    choices: { id: number; name: string }[];
}

/** A question put to the viewer, as the portal shows it. */
export interface Asked {
    feedback_id: number;
    service_id: string;
    name: string;
    question: string;
    due_on: string;
    open: boolean;
    answer: string | null;
}

export const ANSWER_PATH = '/api/service-feedback';

export function feedbackPath(serviceId: number): string {
    return `/api/services/${serviceId}/feedback`;
}

/** The portal section `service_feedback`, or `null` while the service catalog is off. */
export function askedSection(sections: Record<string, unknown> | undefined): Asked[] | null {
    const section = sections?.service_feedback;
    if (typeof section !== 'object' || section === null) return null;
    const { questions } = section as { questions?: unknown };
    return Array.isArray(questions) ? (questions as Asked[]) : null;
}

/** `YYYY-MM-DD` of the day `days` after `from`, in local time: the deadline the form offers. */
export function dayAfter(from: Date, days: number): string {
    const day = new Date(from.getFullYear(), from.getMonth(), from.getDate() + days);
    const pad = (value: number) => String(value).padStart(2, '0');
    return `${day.getFullYear()}-${pad(day.getMonth() + 1)}-${pad(day.getDate())}`;
}

/** `TT.MM.JJJJ` for `YYYY-MM-DD`; anything else unchanged. */
export function germanDate(day: string): string {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
    return match ? `${match[3]}.${match[2]}.${match[1]}` : day;
}

/** How many of a question's persons answered. */
export function answered(request: Request): number {
    return request.answers.filter((answer) => answer.answer !== null).length;
}

/** A text field of a submitted form, trimmed; `''` for a missing one. */
export function formText(data: FormData, name: string): string {
    const value = data.get(name);
    return typeof value === 'string' ? value.trim() : '';
}
