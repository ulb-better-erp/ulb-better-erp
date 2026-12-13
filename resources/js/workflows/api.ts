// The workflow engine (issue 38, WF-01) over REST: the same commands MCP offers. Pure helpers describe a
// definition in German for the editor's preview.

import { t } from '../i18n';

export { command as call } from '../http/command';

export type Category = 'todo' | 'in_progress' | 'done';

export interface State {
    key: string;
    label: string;
    category: Category;
}

export type Condition = { type: 'permission'; key: string } | { type: 'assignee' } | { type: 'hook'; key: string };
export type Validator = { type: 'comment' };
export type PostFunction =
    | { type: 'assign_to_actor' }
    | { type: 'unassign' }
    | { type: 'set_resolution'; value: string }
    | { type: 'clear_resolution' }
    | { type: 'hook'; key: string }
    | { type: 'feedback'; message: string };

export interface Transition {
    key: string;
    label: string;
    from: string[];
    to: string;
    conditions: Condition[];
    validators: Validator[];
    post_functions: PostFunction[];
}

export interface Definition {
    states: State[];
    initial: string;
    transitions: Transition[];
}

export const workflowsPath = '/api/workflows';

/** A call to run while the page shows it as busy. */
export type Action = () => Promise<unknown>;

/** The text of field `name` of a form; empty when missing or a file. */
export function textOf(form: FormData, name: string): string {
    const value = form.get(name);
    return typeof value === 'string' ? value : '';
}

export function versionsPath(workflowId: number): string {
    return `/api/workflows/${workflowId}/versions`;
}

export const bindingsPath = '/api/workflow-bindings';

export function transitionPath(artifact: string): string {
    return `/api/workflow-documents/${encodeURIComponent(artifact)}/transitions`;
}

/** The definition a new workflow starts with: open, then done. */
export function starter(): Definition {
    return {
        states: [
            { key: 'offen', label: t('workflows.starter.open'), category: 'todo' },
            { key: 'erledigt', label: t('workflows.starter.done'), category: 'done' },
        ],
        initial: 'offen',
        transitions: [
            {
                key: 'erledigen',
                label: t('workflows.starter.finish'),
                from: ['offen'],
                to: 'erledigt',
                conditions: [],
                validators: [],
                post_functions: [],
            },
            {
                key: 'wieder_oeffnen',
                label: t('workflows.starter.reopen'),
                from: ['erledigt'],
                to: 'offen',
                conditions: [],
                validators: [],
                post_functions: [],
            },
        ],
    };
}

/** The definition as the editor shows it: indented JSON. */
export function definitionText(definition: Definition): string {
    return JSON.stringify(definition, null, 2);
}

/**
 * Rows that show `text` without a scroll bar even where a narrow screen wraps its
 * lines (about 36 monospace characters per row), so the editor never clips its text.
 */
export function rowsFor(text: string, perRow = 36): number {
    return text.split('\n').reduce((rows, line) => rows + Math.max(1, Math.ceil(line.length / perRow)), 1);
}

/** The editor's text as JSON, or the parser's message. */
export function parseDefinition(text: string): { ok: true; value: unknown } | { ok: false; message: string } {
    try {
        return { ok: true, value: JSON.parse(text) as unknown };
    } catch (error) {
        return { ok: false, message: (error as Error).message };
    }
}

export function categoryLabel(category: Category): string {
    return t(`workflows.category.${category === 'in_progress' ? 'inProgress' : category}`);
}

/** The label of state `key`, or the key itself when the definition lacks it. */
export function stateLabel(definition: Definition, key: string): string {
    return definition.states.find((state) => state.key === key)?.label ?? key;
}

export function fromLabel(definition: Definition, transition: Transition): string {
    if (transition.from.length === 0) return t('workflows.fromAny');
    return transition.from.map((key) => stateLabel(definition, key)).join(', ');
}

/** Conditions, validators and post-functions of a transition in German, one line each. */
export function rulesOf(transition: Transition): string[] {
    const lines: string[] = [];
    for (const condition of transition.conditions) {
        if (condition.type === 'permission') lines.push(t('workflows.rule.permission', { key: condition.key }));
        else if (condition.type === 'hook') lines.push(t('workflows.rule.condition', { key: condition.key }));
        else lines.push(t('workflows.rule.assignee'));
    }
    for (const validator of transition.validators) {
        if (validator.type === 'comment') lines.push(t('workflows.rule.comment'));
    }
    for (const post of transition.post_functions) {
        switch (post.type) {
            case 'assign_to_actor':
                lines.push(t('workflows.rule.assignToActor'));
                break;
            case 'unassign':
                lines.push(t('workflows.rule.unassign'));
                break;
            case 'set_resolution':
                lines.push(t('workflows.rule.setResolution', { value: post.value }));
                break;
            case 'clear_resolution':
                lines.push(t('workflows.rule.clearResolution'));
                break;
            case 'hook':
                lines.push(t('workflows.rule.hook', { key: post.key }));
                break;
            case 'feedback':
                lines.push(t('workflows.rule.feedback', { message: post.message }));
                break;
        }
    }
    return lines;
}

/** The page of one document on its workflow, with its approvals. */
export function documentPath(artifact: string): string {
    return `/workflows/documents/${encodeURIComponent(artifact)}`;
}
