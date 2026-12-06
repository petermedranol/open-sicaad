import { HttpParams } from '@angular/common/http';

/** Contrato de listas (docs/users/01-spec-access-model.md regla 10). */
export const PER_PAGE_OPTIONS = [5, 10, 25, 50] as const;

export type SortDir = 'asc' | 'desc';
export type FilterValue = string | number | boolean | null | undefined;

export interface ListQuery {
  page: number;
  per_page: number;
  search?: string;
  sort?: string;
  dir?: SortDir;
  filter?: Record<string, FilterValue>;
}

export interface ListMeta {
  page: number;
  per_page: number;
  total: number;
  last_page: number;
}

export interface ListResponse<T> {
  data: T[];
  meta: ListMeta;
}

/** page, per_page, search, sort, dir y filter[campo]; omite lo vacío. */
export function toHttpParams(q: ListQuery): HttpParams {
  let p = new HttpParams().set('page', q.page).set('per_page', q.per_page);
  const search = q.search?.trim();
  if (search) p = p.set('search', search);
  if (q.sort) p = p.set('sort', q.sort).set('dir', q.dir ?? 'asc');
  for (const [k, v] of Object.entries(q.filter ?? {})) {
    if (v !== null && v !== undefined && v !== '') p = p.set(`filter[${k}]`, String(v));
  }
  return p;
}
