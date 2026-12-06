import { toHttpParams } from './list';

describe('toHttpParams', () => {
  it('arma page, per_page, search, sort, dir y filter[campo]; omite lo vacío', () => {
    const p = toHttpParams({ page: 2, per_page: 10, search: ' ana ', sort: 'name', dir: 'desc', filter: { active: 'true', campus: '', x: null } });
    expect(p.get('page')).toBe('2');
    expect(p.get('per_page')).toBe('10');
    expect(p.get('search')).toBe('ana');
    expect(p.get('sort')).toBe('name');
    expect(p.get('dir')).toBe('desc');
    expect(p.get('filter[active]')).toBe('true');
    expect(p.has('filter[campus]')).toBe(false);
    expect(p.has('filter[x]')).toBe(false);
  });
  it('sin orden no manda dir', () => {
    expect(toHttpParams({ page: 1, per_page: 5 }).has('dir')).toBe(false);
  });
});
