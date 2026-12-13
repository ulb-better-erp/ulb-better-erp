import { describe, expect, it } from 'vitest';

import { entityPath, kindKey, listPath, shortName } from './types';

describe('catalog paths', () => {
    it('encodes every part of a reference into the entity page', () => {
        expect(entityPath('component:default/opac')).toBe('/catalog/component/default/opac');
        expect(entityPath('system:default/petstore@example.com')).toBe(
            '/catalog/system/default/petstore%40example.com',
        );
        expect(entityPath('api:ulb/a?b#c')).toBe('/catalog/api/ulb/a%3Fb%23c');
    });

    it('changes one filter and keeps the others', () => {
        expect(listPath({})).toBe('/catalog');
        expect(listPath({ q: 'such' }, { kind: 'api' })).toBe('/catalog?q=such&kind=api');
        expect(listPath({ kind: 'api', q: 'a&b' }, { kind: null })).toBe('/catalog?q=a%26b');
        expect(listPath({ owner: 'group:default/x' })).toBe('/catalog?owner=group%3Adefault%2Fx');
    });

    it('names shown kinds in German and leaves others alone', () => {
        expect(kindKey('api')).toBe('catalog.kind.api');
        expect(kindKey('group')).toBeNull();
        expect(shortName('group:default/katalogdienste')).toBe('katalogdienste');
    });
});
