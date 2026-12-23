/**
 * The icons of the web client (DS-ICO-01, okf/design/components.md). An icon is decoration beside a
 * text or inside a control that has its own accessible name, so it is always hidden from assistive
 * technology (WCAG 1.1.1) and takes the colour of its text. No other file draws an `<svg>`.
 */
export const icons = {
    home: 'M3 10.5 12 3l9 7.5M5.5 9v11h13V9',
    user: 'M12 12a4 4 0 1 0 0-8 4 4 0 0 0 0 8ZM4.5 20.5a7.5 7.5 0 0 1 15 0',
    search: 'M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14ZM20 20l-4-4',
    space: 'M9.5 3.5 7.5 20.5M16.5 3.5l-2 17M4 9h17M3 15h17',
    news: 'M5 4h14v16H5zM8.5 8.5h7M8.5 12h7M8.5 15.5h4',
    moon: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5Z',
    zone: 'M12 3 4.5 6v5.5c0 4.5 3 8 7.5 9.5 4.5-1.5 7.5-5 7.5-9.5V6Z',
    leave: 'M10 4H5v16h5M15 8l4 4-4 4M19 12H9.5',
    collapse: 'm7 6 6 6-6 6M13 6l6 6-6 6',
    expand: 'm17 6-6 6 6 6M11 6l-6 6 6 6',
    remove: 'M6 6l12 12M18 6 6 18',
    up: 'm6 15 6-6 6 6',
    down: 'm6 9 6 6 6-6',
    inbox: 'M4 13.5 6.5 5h11l2.5 8.5V19H4ZM4 13.5h5l1 2h4l1-2h5',
    catalog: 'M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z',
    chart: 'M4 20h16M7 16v-5M12 16V7M17 16v-8',
    target: 'M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18M12 7a5 5 0 1 0 0 10a5 5 0 1 0 0-10M12 11a1 1 0 1 0 0 2a1 1 0 1 0 0-2',
    flow: 'M6 4.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM18 15.5a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM6 8.5v3a3 3 0 0 0 3 3h6a3 3 0 0 1 3 1',
} as const;

export type IconName = keyof typeof icons;

/** Whether a name from the server is one of the icons. */
export function isIconName(name: string): name is IconName {
    return Object.hasOwn(icons, name);
}

export default function Icon({ name }: { name: IconName }) {
    return (
        <svg
            aria-hidden="true"
            focusable="false"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
            className="h-4 w-4 shrink-0"
        >
            <path d={icons[name]} />
        </svg>
    );
}
