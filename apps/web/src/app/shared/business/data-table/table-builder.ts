import { TemplateRef } from '@angular/core';
import { Observable } from 'rxjs';
import { ListQuery, ListResponse, PER_PAGE_OPTIONS, SortDir } from '../../../core/models/list';
import { SelectOption } from '../../ui/enhanced-select';

export interface CellContext<T> {
  $implicit: T;
  row: T;
  /** Término de búsqueda vigente (por si la plantilla quiere resaltar). */
  search: string;
}

export interface TableColumn<T> {
  key: string;
  label: string;
  sortable?: boolean;
  /** Resalta coincidencias de la búsqueda (texto, nunca HTML). */
  highlight?: boolean;
  align?: 'left' | 'center' | 'right';
  width?: string;
  /** Plantilla propia de celda; sin ella se muestra `row[key]`. */
  template?: TemplateRef<CellContext<T>>;
}

export interface TableAction<T> {
  id: string;
  label: string;
  icon: string;
  danger?: boolean;
  visible?: (row: T) => boolean;
  handler: (row: T) => void;
}

export interface TableFilter {
  key: string;
  label: string;
  type: 'select' | 'boolean';
  options?: SelectOption[];
  optionsLoader?: () => Observable<SelectOption[]>;
}

export interface EmptyState {
  title: string;
  description?: string;
  action?: { label: string; handler: () => void };
}

export type Breakpoint = 'sm' | 'md' | 'lg';
export const BREAKPOINT_PX: Record<Breakpoint, number> = { sm: 640, md: 768, lg: 1024 };

export type TableLoader<T> = (query: ListQuery) => Observable<ListResponse<T>>;

/** Configuración inmutable que consume `app-data-table`. */
export interface TableConfig<T> {
  loader: TableLoader<T>;
  columns: TableColumn<T>[];
  actions: TableAction<T>[];
  filters: TableFilter[];
  searchPlaceholder: string | null;
  itemsPerPage: number;
  pageSizeOptions: number[];
  defaultSort: { key: string; dir: SortDir } | null;
  stateKey: string | null;
  mobileCard: TemplateRef<CellContext<T>> | null;
  breakpoint: Breakpoint;
  emptyState: EmptyState;
  rowLabel: (row: T) => string;
}

/** API fluida para configurar la tabla (inspirada en el TableBuilder de v5). */
export class TableBuilder<T> {
  private cfg: TableConfig<T> = {
    loader: () => { throw new Error('TableBuilder: falta withLoader()'); },
    columns: [],
    actions: [],
    filters: [],
    searchPlaceholder: null,
    itemsPerPage: 5,
    pageSizeOptions: [...PER_PAGE_OPTIONS],
    defaultSort: null,
    stateKey: null,
    mobileCard: null,
    breakpoint: 'md',
    emptyState: { title: 'Sin resultados' },
    rowLabel: () => 'fila',
  };
  private labelSet = false;

  withLoader(loader: TableLoader<T>): this { this.cfg.loader = loader; return this; }

  addColumn(column: TableColumn<T>): this { this.cfg.columns.push(column); return this; }

  addAction(action: TableAction<T>): this { this.cfg.actions.push(action); return this; }

  addFilter(filter: TableFilter): this { this.cfg.filters.push(filter); return this; }

  withSearch(placeholder = 'Buscar'): this { this.cfg.searchPlaceholder = placeholder; return this; }

  withPagination(opts: { itemsPerPage?: number; options?: number[] } = {}): this {
    if (opts.options?.length) this.cfg.pageSizeOptions = [...opts.options];
    this.cfg.itemsPerPage = opts.itemsPerPage ?? this.cfg.pageSizeOptions[0];
    if (!this.cfg.pageSizeOptions.includes(this.cfg.itemsPerPage)) this.cfg.pageSizeOptions.push(this.cfg.itemsPerPage);
    this.cfg.pageSizeOptions.sort((a, b) => a - b);
    return this;
  }

  withDefaultSort(key: string, dir: SortDir = 'asc'): this { this.cfg.defaultSort = { key, dir }; return this; }

  /** Clave para persistir el estado en PreferencesService (`table.<stateKey>`). */
  withStateKey(key: string): this { this.cfg.stateKey = key; return this; }

  withMobileCard(template: TemplateRef<CellContext<T>>): this { this.cfg.mobileCard = template; return this; }

  withBreakpoint(bp: Breakpoint): this { this.cfg.breakpoint = bp; return this; }

  withEmptyState(state: EmptyState): this { this.cfg.emptyState = state; return this; }

  /** Nombre legible de la fila (aria-label del menú ⋮). Por defecto, el valor de la primera columna. */
  withRowLabel(fn: (row: T) => string): this { this.cfg.rowLabel = fn; this.labelSet = true; return this; }

  build(): TableConfig<T> {
    if (!this.cfg.columns.length) throw new Error('TableBuilder: agrega al menos una columna');
    const first = this.cfg.columns[0];
    const rowLabel = this.labelSet ? this.cfg.rowLabel : (row: T) => String((row as Record<string, unknown>)[first.key] ?? 'fila');
    return {
      ...this.cfg,
      columns: [...this.cfg.columns],
      actions: [...this.cfg.actions],
      filters: [...this.cfg.filters],
      pageSizeOptions: [...this.cfg.pageSizeOptions],
      rowLabel,
    };
  }
}
