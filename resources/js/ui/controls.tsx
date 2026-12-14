import { Link } from '@inertiajs/react';
import {
    useLayoutEffect,
    useRef,
    type AnchorHTMLAttributes,
    type ButtonHTMLAttributes,
    type ComponentProps,
    type InputHTMLAttributes,
    type LiHTMLAttributes,
    type SelectHTMLAttributes,
    type TextareaHTMLAttributes,
    type ReactNode,
    type RefObject,
} from 'react';

import { type ActionKind, type ActionSpec, type FieldSpec, type Registration, uiRegistry } from './registry';

/**
 * The only way to put an interactive control on a page (okf/ai-control/ui-bridge.md). Each control
 * registers its ID, label and state in the page registry; a raw `<button>`, `<a>`, `<input>` or
 * Inertia `<Link>` outside this folder fails the check in `raw-controls.test.ts`.
 */

interface Registered<S> {
    register(spec: S, element: () => Element | null): Registration<S>;
}

function useRegistration<S extends { id: string }>(table: Registered<S>, spec: S, ref: RefObject<Element | null>) {
    const registration = useRef<Registration<S> | null>(null);
    const latest = useRef(spec);
    useLayoutEffect(() => {
        latest.current = spec;
        registration.current?.update(spec);
    });
    useLayoutEffect(() => {
        const current = table.register(latest.current, () => ref.current);
        registration.current = current;
        ref.current?.setAttribute('data-ui-id', current.id);
        return () => {
            current.dispose();
            registration.current = null;
        };
    }, [table, spec.id, ref]);
}

interface ActionProps {
    /** Registry ID `<area>.<name>[:<key>]`. */
    uiId: string;
    /** Accessible name; shown as text when there are no children. */
    label: string;
    /** Present = disabled, with the reason a person is told (AIC-02). */
    disabledReason?: string | null;
    children?: ReactNode;
}

type ButtonProps = ActionProps &
    Omit<ButtonHTMLAttributes<HTMLButtonElement>, 'disabled' | 'onClick' | 'type' | 'children' | 'aria-label'> & {
        type?: 'button' | 'submit';
        onPress?: () => void;
        /** A switch (`role="switch"`): on or off, written to `aria-checked`. */
        checked?: boolean;
        /** A button that opens a menu, dialog or panel: written to `aria-expanded`. */
        expanded?: boolean;
    };

/** A button. Disabled exactly when `disabledReason` is given; the reason is also its tooltip. */
export function ActionButton({
    uiId,
    label,
    disabledReason = null,
    children,
    type = 'button',
    onPress,
    checked,
    expanded,
    title,
    ...rest
}: ButtonProps) {
    const ref = useRef<HTMLButtonElement>(null);
    const kind: ActionKind = type === 'submit' ? 'submit' : checked !== undefined ? 'switch' : 'button';
    const spec: ActionSpec = { id: uiId, label, kind, disabledReason };
    const on = checked ?? expanded;
    if (on !== undefined) spec.on = on;
    useRegistration(uiRegistry.actions, spec, ref);
    return (
        <button
            {...rest}
            ref={ref}
            type={type}
            disabled={disabledReason !== null}
            title={disabledReason ?? title}
            aria-label={children === undefined ? undefined : label}
            role={checked === undefined ? undefined : 'switch'}
            aria-checked={checked}
            aria-expanded={expanded}
            onClick={onPress}
        >
            {children ?? label}
        </button>
    );
}

type LinkProps = ActionProps &
    Omit<ComponentProps<typeof Link>, 'as' | 'children' | 'onClick' | 'aria-label' | 'href' | 'method'> & {
        href: string;
        /** A request other than GET renders a button, as Inertia requires. */
        method?: 'get' | 'post' | 'put' | 'patch' | 'delete';
        onPress?: () => void;
    };

/** An Inertia link (same app, no full page load). */
export function ActionLink({
    uiId,
    label,
    disabledReason = null,
    children,
    href,
    method = 'get',
    onPress,
    ...rest
}: LinkProps) {
    const ref = useRef<HTMLElement>(null);
    const spec: ActionSpec = { id: uiId, label, kind: method === 'get' ? 'link' : 'button', disabledReason, href };
    useRegistration(uiRegistry.actions, spec, ref);
    if (disabledReason !== null) {
        // A disabled link is not a link: plain text with the reason, never a dead `href`.
        return (
            <span ref={ref} aria-disabled="true" title={disabledReason} className={rest.className}>
                {children ?? label}
            </span>
        );
    }
    return (
        <Link
            {...rest}
            ref={ref}
            href={href}
            method={method}
            as={method === 'get' ? 'a' : 'button'}
            aria-label={children === undefined ? undefined : label}
            onClick={onPress}
        >
            {children ?? label}
        </Link>
    );
}

type AnchorProps = ActionProps &
    Omit<AnchorHTMLAttributes<HTMLAnchorElement>, 'children' | 'onClick' | 'aria-label' | 'href'> & { href: string };

/** A full page load: another deployment or an identity provider. */
export function ActionAnchor({ uiId, label, disabledReason = null, children, href, ...rest }: AnchorProps) {
    const ref = useRef<HTMLElement>(null);
    useRegistration(uiRegistry.actions, { id: uiId, label, kind: 'link', disabledReason, href }, ref);
    if (disabledReason !== null) {
        return (
            <span ref={ref} aria-disabled="true" title={disabledReason} className={rest.className}>
                {children ?? label}
            </span>
        );
    }
    return (
        <a
            {...rest}
            ref={ref as RefObject<HTMLAnchorElement>}
            href={href}
            aria-label={children === undefined ? undefined : label}
        >
            {children ?? label}
        </a>
    );
}

type OptionProps = ActionProps &
    Omit<LiHTMLAttributes<HTMLLIElement>, 'onClick' | 'children' | 'role' | 'aria-label' | 'aria-selected'> & {
        /** The active option of its combobox (`aria-activedescendant` names it). */
        selected: boolean;
        onPress: () => void;
    };

/**
 * An option of a listbox that a combobox drives (APG combobox pattern, #285): focus stays in the field,
 * the option is only pointed at. It registers as a button, so the bridge sees and presses it like any action.
 */
export function ActionOption({
    uiId,
    label,
    disabledReason = null,
    children,
    selected,
    onPress,
    ...rest
}: OptionProps) {
    const ref = useRef<HTMLLIElement>(null);
    useRegistration(uiRegistry.actions, { id: uiId, label, kind: 'button', disabledReason }, ref);
    return (
        <li
            {...rest}
            ref={ref}
            role="option"
            aria-selected={selected}
            aria-disabled={disabledReason === null ? undefined : true}
            title={disabledReason ?? undefined}
            // Keeps the focus in the field, so the combobox keeps its keyboard.
            onMouseDown={(event) => event.preventDefault()}
            onClick={disabledReason === null ? onPress : undefined}
        >
            {children ?? label}
        </li>
    );
}

/**
 * The validation message of a field and the id of its `FieldError` (DS-FRM-02): a field that can show
 * an error names the element that says why, so a screen reader on the field hears it.
 */
type FieldErrorLink = { error?: undefined; errorId?: undefined } | { error: string | null; errorId: string };

type FieldProps = Omit<InputHTMLAttributes<HTMLInputElement>, 'aria-label' | 'aria-invalid' | 'aria-describedby'> & {
    uiId: string;
    /** Accessible name; set as `aria-label` unless `labelled` says a `<label>` around the field names it. */
    label: string;
    labelled?: boolean;
} & FieldErrorLink;

/** A text-like input. Its value is read from the element; its state from the registry. */
export function Field({
    uiId,
    label,
    labelled = false,
    error = null,
    errorId,
    type = 'text',
    required = false,
    ...rest
}: FieldProps) {
    if (error !== null && !errorId) throw new Error(`Field ${uiId} shows an error without the id of its FieldError`);
    const ref = useRef<HTMLInputElement>(null);
    const spec: FieldSpec = { id: uiId, label, type, required, error };
    useRegistration(uiRegistry.fields, spec, ref);
    return (
        <input
            {...rest}
            ref={ref}
            type={type}
            required={required}
            aria-label={labelled ? undefined : label}
            aria-invalid={error !== null ? true : undefined}
            aria-describedby={error !== null ? errorId : undefined}
        />
    );
}

type TextAreaProps = Omit<
    TextareaHTMLAttributes<HTMLTextAreaElement>,
    'aria-label' | 'aria-invalid' | 'aria-describedby'
> & {
    uiId: string;
    /** Accessible name; set as `aria-label` unless `labelled` says a `<label>` around the field names it. */
    label: string;
    labelled?: boolean;
} & FieldErrorLink;

/** A multi-line text field, registered like `Field` with the type `textarea`. */
export function TextArea({
    uiId,
    label,
    labelled = false,
    error = null,
    errorId,
    required = false,
    ...rest
}: TextAreaProps) {
    if (error !== null && !errorId) throw new Error(`TextArea ${uiId} shows an error without the id of its FieldError`);
    const ref = useRef<HTMLTextAreaElement>(null);
    const spec: FieldSpec = { id: uiId, label, type: 'textarea', required, error };
    useRegistration(uiRegistry.fields, spec, ref);
    return (
        <textarea
            {...rest}
            ref={ref}
            required={required}
            aria-label={labelled ? undefined : label}
            aria-invalid={error !== null ? true : undefined}
            aria-describedby={error !== null ? errorId : undefined}
        />
    );
}

type SelectProps = Omit<
    SelectHTMLAttributes<HTMLSelectElement>,
    'aria-label' | 'aria-invalid' | 'aria-describedby' | 'children' | 'multiple'
> & {
    uiId: string;
    /** Accessible name; set as `aria-label` unless `labelled` says a `<label>` around the field names it. */
    label: string;
    labelled?: boolean;
    /** The choices in order: the value sent and the text shown. */
    options: { value: string; label: string }[];
} & FieldErrorLink;

/** A choice from a fixed list, registered like `Field` with the type `select`; the bridge fills it by value. */
export function Select({
    uiId,
    label,
    labelled = false,
    error = null,
    errorId,
    required = false,
    options,
    ...rest
}: SelectProps) {
    if (error !== null && !errorId) throw new Error(`Select ${uiId} shows an error without the id of its FieldError`);
    const ref = useRef<HTMLSelectElement>(null);
    const spec: FieldSpec = { id: uiId, label, type: 'select', required, error };
    useRegistration(uiRegistry.fields, spec, ref);
    return (
        <select
            {...rest}
            ref={ref}
            required={required}
            aria-label={labelled ? undefined : label}
            aria-invalid={error !== null ? true : undefined}
            aria-describedby={error !== null ? errorId : undefined}
        >
            {options.map((option) => (
                <option key={option.value} value={option.value}>
                    {option.label}
                </option>
            ))}
        </select>
    );
}

/** The one place a form says why a field is invalid (DS-FRM-02): `role="alert"`, with the id its fields name. */
/** A message about the page, not about one field (a failed load): announced like a field error. */
export function Alert({ children, className = '' }: { children: ReactNode; className?: string }) {
    return (
        <p role="alert" className={`text-sm text-red-700 dark:text-red-300 ${className}`.trim()}>
            {children}
        </p>
    );
}

export function FieldError({
    id,
    error,
    className = '',
}: {
    id: string;
    error: string | null | undefined;
    className?: string;
}) {
    if (error === null || error === undefined || error === '') return null;
    return (
        <p id={id} role="alert" className={`text-sm text-red-700 dark:text-red-300 ${className}`.trim()}>
            {error}
        </p>
    );
}
