// What the docs page receives (issue 340; crates/bundles/software-catalog/src/docs.rs).
import { entityPath } from './types';

export type NavItem =
    | { kind: 'page'; title: string; path: string }
    | { kind: 'link'; title: string; url: string }
    | { kind: 'section'; title: string; items: NavItem[] };

export interface Site {
    name: string;
    docs_dir: string;
    nav: NavItem[];
    problems: string[];
}

/** Every element a docs page may hold; the server produces nothing else. */
export type Tag =
    | 'p'
    | 'h1'
    | 'h2'
    | 'h3'
    | 'h4'
    | 'h5'
    | 'h6'
    | 'blockquote'
    | 'pre'
    | 'code'
    | 'ul'
    | 'ol'
    | 'li'
    | 'table'
    | 'thead'
    | 'tbody'
    | 'tr'
    | 'th'
    | 'td'
    | 'em'
    | 'strong'
    | 'del'
    | 'a'
    | 'img'
    | 'hr'
    | 'br';

export type Target =
    | { kind: 'page'; path: string; anchor: string | null }
    | { kind: 'anchor'; id: string }
    | { kind: 'web'; url: string };

export interface Element {
    tag: Tag;
    id?: string;
    target?: Target;
    image?: string;
    alt?: string;
    children: DocNode[];
}

export type DocNode = string | Element;

export interface DocPage {
    path: string;
    title: string;
    nodes: DocNode[];
}

export type DocsView = { kind: 'site'; site: Site; page: DocPage; stale: boolean } | { kind: 'link'; url: string };

/**
 * The element id of a docs anchor. Headings name their own ids, so a heading "Inhalt" would take the
 * id of the app's main area (`inhalt`, the skip link's target); the prefix keeps the two apart.
 */
export function anchorId(id: string): string {
    return `doc-${id}`;
}

/** The docs page of an entity, at `page` (a path below the docs folder) and `anchor`. */
export function docsPath(reference: string, page: string | null = null, anchor: string | null = null): string {
    const query = page === null ? '' : `?page=${encodeURIComponent(page)}`;
    const hash = anchor === null ? '' : `#${encodeURIComponent(anchorId(anchor))}`;
    return `${entityPath(reference)}/docs${query}${hash}`;
}

/** The address of a picture of the docs folder; served inert by the server. */
export function picturePath(reference: string, path: string): string {
    return `${entityPath(reference)}/docs-pictures?path=${encodeURIComponent(path)}`;
}

/** Where a link of a docs page goes: inside the app, on the page, or out to the web. */
export function hrefOf(reference: string, target: Target): { href: string; inside: boolean } {
    switch (target.kind) {
        case 'page':
            return { href: docsPath(reference, target.path, target.anchor), inside: true };
        case 'anchor':
            return { href: `#${encodeURIComponent(anchorId(target.id))}`, inside: false };
        default:
            return { href: target.url, inside: false };
    }
}

/** The text of nodes, for the accessible name of a link; pictures count with their alt text. */
export function textOf(nodes: DocNode[]): string {
    return nodes
        .map((node) => {
            if (typeof node === 'string') return node;
            if (node.tag === 'img') return node.alt ?? '';
            return textOf(node.children);
        })
        .join('');
}

/**
 * Headings one level down: the page title is the page's only `h1`, so a document's `# Heading`
 * becomes `h2`; `h6` stays `h6`.
 */
export function shifted(tag: Tag): Tag {
    const level = /^h([1-6])$/.exec(tag);
    if (level === null) return tag;
    return `h${Math.min(Number(level[1]) + 1, 6)}` as Tag;
}

/** Whether a nav entry holds the page shown, so its section says where the reader is. */
export function holds(item: NavItem, path: string): boolean {
    switch (item.kind) {
        case 'page':
            return item.path === path;
        case 'section':
            return item.items.some((inner) => holds(inner, path));
        default:
            return false;
    }
}
