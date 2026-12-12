// Where the wiki of a space lives on the page and in the commands (#35).

/** The wiki page of a space, with `pageId` open when given. */
export function wikiPath(spaceId: number, pageId?: number): string {
    return pageId === undefined ? `/wiki/spaces/${spaceId}` : `/wiki/spaces/${spaceId}?page=${pageId}`;
}

/** The command path of a space's wiki (`wiki.store`), or of one page (`wiki.update`). */
export function pagesPath(spaceId: number, pageId?: number): string {
    return pageId === undefined ? `/api/spaces/${spaceId}/wiki` : `/api/spaces/${spaceId}/wiki/${pageId}`;
}

/** The value of a form field as the command takes it: text, trimmed only for the title. */
export function fieldOf(form: FormData, name: string): string {
    const value = form.get(name);
    return typeof value === 'string' ? value : '';
}
