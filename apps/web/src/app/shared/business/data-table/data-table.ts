import { BreakpointObserver } from '@angular/cdk/layout';
import { NgTemplateOutlet } from '@angular/common';
import { ChangeDetectionStrategy, Component, DestroyRef, effect, inject, input, output, signal, untracked, computed } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { NgIcon } from '@ng-icons/core';
import { Subscription } from 'rxjs';
import { ListMeta, ListQuery, SortDir } from '../../../core/models/list';
import { PreferencesService } from '../../../core/services/preferences.service';
import { EnhancedSelectComponent, SelectOption } from '../../ui/enhanced-select';
import { highlightParts } from './highlight';
import { RowActionsComponent } from './row-actions';
import { BREAKPOINT_PX, TableColumn, TableConfig } from './table-builder';

export interface TableState {
  search: string;
  filters: Record<string, string>;
  page: number;
  perPage: number;
  sort: string | null;
  dir: SortDir;
}

const SEARCH_DEBOUNCE_MS = 300;
const BOOLEAN_OPTIONS: SelectOption[] = [{ value: 'true', label: 'Sí' }, { value: 'false', label: 'No' }];

/**
 * Tabla con datos del servidor (contrato de listas). Paginación, búsqueda (debounce 300 ms), orden y filtros
 * en el servidor; cancela la petición anterior; el estado se persiste en `PreferencesService` (`table.<stateKey>`).
 * Configurar con `TableBuilder` y pasar `[config]`. API pública: `refresh()`, `(rowClick)`.
 */
@Component({
  selector: 'app-data-table',
  imports: [NgTemplateOutlet, NgIcon, RowActionsComponent, EnhancedSelectComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (cfg(); as c) {
      <section class="surface-card" aria-label="Listado">
        <!-- Barra de herramientas -->
        @if (c.searchPlaceholder || c.filters.length) {
          <div class="flex flex-wrap items-end gap-3 border-b border-line p-3">
            @if (c.searchPlaceholder) {
              <div class="relative min-w-56 flex-1 sm:max-w-sm">
                <label for="dt-search-{{ uid }}" class="sr-only">{{ c.searchPlaceholder }}</label>
                <ng-icon name="lucideSearch" size="16" class="pointer-events-none absolute left-3 top-3 z-10 opacity-60" aria-hidden="true" />
                <input id="dt-search-{{ uid }}" type="search" class="input input-bordered w-full pl-9" [placeholder]="c.searchPlaceholder"
                  [value]="searchText()" (input)="onSearchInput($any($event.target).value)" autocomplete="off" />
              </div>
            }
            @for (f of c.filters; track f.key) {
              <div class="w-44">
                <span class="mb-1 block text-xs opacity-70">{{ f.label }}</span>
                <app-enhanced-select [inputId]="'dt-filter-' + f.key" [ariaLabel]="f.label" [placeholder]="'Todos'" [clearable]="true"
                  [options]="filterOptions()[f.key] ?? []" [value]="filterValue(f.key)" (valueChange)="setFilter(f.key, $event)" />
              </div>
            }
            <button type="button" class="btn btn-ghost btn-square" aria-label="Actualizar listado" data-testid="dt-refresh" (click)="refresh()">
              <ng-icon name="lucideRotateCw" size="18" [class.animate-spin]="loading()" aria-hidden="true" />
            </button>
          </div>
        }

        <p class="sr-only" aria-live="polite" data-testid="dt-live">{{ loading() ? 'Cargando' : meta().total + ' resultados' }}</p>

        @if (error()) {
          <div class="p-6 text-center" role="alert" data-testid="dt-error">
            <ng-icon name="lucideCircleAlert" size="28" class="text-error" aria-hidden="true" />
            <p class="mt-2 font-medium">No se pudo cargar el listado</p>
            <p class="text-sm opacity-70">{{ error() }}</p>
            <button type="button" class="btn btn-primary btn-sm mt-3" (click)="refresh()">Reintentar</button>
          </div>
        } @else if (!loading() && meta().total === 0) {
          <div class="p-8 text-center" data-testid="dt-empty">
            <ng-icon [name]="hasCriteria() ? 'lucideSearchX' : 'lucideInbox'" size="32" class="opacity-50" aria-hidden="true" />
            @if (hasCriteria()) {
              <p class="mt-2 font-medium">Sin resultados para tu búsqueda</p>
              <p class="text-sm opacity-70">Prueba con otros términos o quita los filtros.</p>
              <button type="button" class="btn btn-sm mt-3" (click)="clearCriteria()">Limpiar búsqueda y filtros</button>
            } @else {
              <p class="mt-2 font-medium">{{ c.emptyState.title }}</p>
              @if (c.emptyState.description) { <p class="text-sm opacity-70">{{ c.emptyState.description }}</p> }
              @if (c.emptyState.action; as act) {
                <button type="button" class="btn btn-primary btn-sm mt-3" (click)="act.handler()">{{ act.label }}</button>
              }
            }
          </div>
        } @else if (mobile()) {
          <!-- Tarjetas (móvil) -->
          <ul class="divide-y divide-line" [class.opacity-60]="loading() && rows().length">
            @if (loading() && !rows().length) {
              @for (i of skeleton(); track i) { <li class="h-20 p-3"><div class="skeleton h-full w-full"></div></li> }
            }
            @for (row of rows(); track $index) {
              <li class="flex items-start gap-2 p-3" data-testid="dt-card">
                <div class="min-w-0 flex-1" [class.cursor-pointer]="clickableRows()" [attr.tabindex]="clickableRows() ? 0 : null" [attr.role]="clickableRows() ? 'button' : null" (click)="onRowClick(row)" (keydown.enter)="onRowClick(row)">
                  @if (c.mobileCard) {
                    <ng-container *ngTemplateOutlet="c.mobileCard; context: ctx(row)" />
                  } @else {
                    @for (col of c.columns; track col.key) {
                      <div class="text-sm"><span class="opacity-60">{{ col.label }}: </span>{{ text(col, row) }}</div>
                    }
                  }
                </div>
                @if (c.actions.length) { <app-row-actions [actions]="c.actions" [row]="row" [rowLabel]="c.rowLabel(row)" /> }
              </li>
            }
          </ul>
        } @else {
          <!-- Tabla (escritorio) -->
          <div class="overflow-x-auto">
            <table class="table table-sm" [attr.aria-busy]="loading()">
              <thead>
                <tr>
                  @for (col of c.columns; track col.key) {
                    <th scope="col" [style.width]="col.width ?? null" [class]="alignClass(col)" [attr.aria-sort]="ariaSort(col)">
                      @if (col.sortable) {
                        <button type="button" class="inline-flex items-center gap-1 font-semibold hover:text-primary" [attr.data-sort]="col.key" (click)="toggleSort(col)">
                          {{ col.label }}
                          <ng-icon [name]="sortIcon(col)" size="14" [class.opacity-40]="state().sort !== col.key" aria-hidden="true" />
                        </button>
                      } @else { {{ col.label }} }
                    </th>
                  }
                  @if (c.actions.length) { <th scope="col" class="w-12"><span class="sr-only">Acciones</span></th> }
                </tr>
              </thead>
              <tbody [class.opacity-60]="loading() && rows().length">
                @if (loading() && !rows().length) {
                  @for (i of skeleton(); track i) {
                    <tr class="h-11" aria-hidden="true">
                      @for (col of c.columns; track col.key) { <td><div class="skeleton h-4 w-3/4"></div></td> }
                      @if (c.actions.length) { <td></td> }
                    </tr>
                  }
                }
                @for (row of rows(); track $index) {
                  <tr class="h-11 hover:bg-base-200" [class.cursor-pointer]="clickableRows()" (click)="onRowClick(row)" data-testid="dt-row">
                    @for (col of c.columns; track col.key) {
                      <td [class]="alignClass(col)">
                        @if (col.template) {
                          <ng-container *ngTemplateOutlet="col.template; context: ctx(row)" />
                        } @else if (col.highlight && state().search) {
                          @for (p of parts(col, row); track $index) {@if (p.match) {<mark class="rounded bg-primary/20 text-inherit">{{ p.text }}</mark>} @else {<span>{{ p.text }}</span>}}
                        } @else { {{ text(col, row) }} }
                      </td>
                    }
                    @if (c.actions.length) {
                      <td class="text-right" (click)="$event.stopPropagation()">
                        <app-row-actions [actions]="c.actions" [row]="row" [rowLabel]="c.rowLabel(row)" />
                      </td>
                    }
                  </tr>
                }
              </tbody>
            </table>
          </div>
        }

        <!-- Pie: rango, tamaño de página y paginación -->
        @if (meta().total > 0 || loading()) {
          <div class="flex flex-wrap items-center justify-between gap-3 border-t border-line p-3 text-sm">
            <span class="tabular-nums opacity-70" data-testid="dt-range">{{ rangeText() }}</span>
            <div class="flex flex-wrap items-center gap-3">
              <label class="flex items-center gap-2">
                <span class="opacity-70">Filas</span>
                <select class="select select-sm select-bordered w-20" aria-label="Filas por página" [value]="state().perPage" (change)="setPerPage(+$any($event.target).value)">
                  @for (n of c.pageSizeOptions; track n) { <option [value]="n" [selected]="n === state().perPage">{{ n }}</option> }
                </select>
              </label>
              <nav class="join" aria-label="Paginación">
                <button type="button" class="btn btn-sm join-item" aria-label="Página anterior" [disabled]="state().page <= 1 || loading()" (click)="goTo(state().page - 1)">
                  <ng-icon name="lucideChevronLeft" size="16" aria-hidden="true" />
                </button>
                @for (p of pages(); track $index) {
                  @if (p === 0) { <span class="btn btn-sm join-item btn-disabled">…</span> } @else {
                    <button type="button" class="btn btn-sm join-item tabular-nums" [class.btn-primary]="p === state().page" [attr.aria-current]="p === state().page ? 'page' : null"
                      [attr.aria-label]="'Página ' + p" (click)="goTo(p)">{{ p }}</button>
                  }
                }
                <button type="button" class="btn btn-sm join-item" aria-label="Página siguiente" [disabled]="state().page >= meta().last_page || loading()" (click)="goTo(state().page + 1)">
                  <ng-icon name="lucideChevronRight" size="16" aria-hidden="true" />
                </button>
              </nav>
            </div>
          </div>
        }
      </section>
    }
  `,
})
export class DataTableComponent<T extends object> {
  private static seq = 0;
  protected readonly uid = ++DataTableComponent.seq;

  readonly config = input.required<TableConfig<T>>();
  /** Con true las filas son clicables y emiten `rowClick`. */
  readonly clickableRows = input(false);
  readonly rowClick = output<T>();

  private readonly prefs = inject(PreferencesService);
  private readonly bp = inject(BreakpointObserver);
  private readonly destroyRef = inject(DestroyRef);
  private sub?: Subscription;
  private bpSub?: Subscription;
  private searchTimer?: ReturnType<typeof setTimeout>;

  protected readonly cfg = signal<TableConfig<T> | null>(null);
  readonly state = signal<TableState>({ search: '', filters: {}, page: 1, perPage: 5, sort: null, dir: 'asc' });
  protected readonly searchText = signal('');
  readonly rows = signal<T[]>([]);
  readonly meta = signal<ListMeta>({ page: 1, per_page: 5, total: 0, last_page: 1 });
  readonly loading = signal(true);
  readonly error = signal('');
  protected readonly mobile = signal(false);
  protected readonly filterOptions = signal<Record<string, SelectOption[]>>({});

  protected readonly skeleton = computed(() => Array.from({ length: this.state().perPage }, (_, i) => i));
  protected readonly hasCriteria = computed(() => !!this.state().search || Object.values(this.state().filters).some((v) => v !== ''));
  protected readonly rangeText = computed(() => {
    const { page, per_page, total } = this.meta();
    if (!total) return 'Sin resultados';
    return `Mostrando ${(page - 1) * per_page + 1}–${Math.min(total, page * per_page)} de ${total}`;
  });
  protected readonly pages = computed<number[]>(() => {
    const last = this.meta().last_page;
    const cur = this.state().page;
    if (last <= 7) return Array.from({ length: last }, (_, i) => i + 1);
    const set = new Set([1, last, cur - 1, cur, cur + 1].filter((n) => n >= 1 && n <= last));
    const sorted = [...set].sort((a, b) => a - b);
    const out: number[] = [];
    sorted.forEach((n, i) => { if (i && n - sorted[i - 1] > 1) out.push(0); out.push(n); });
    return out; // 0 = "…"
  });

  constructor() {
    effect(() => {
      const c = this.config();
      untracked(() => this.init(c));
    });
    this.destroyRef.onDestroy(() => {
      this.sub?.unsubscribe();
      this.bpSub?.unsubscribe();
      clearTimeout(this.searchTimer);
    });
  }

  // --- API pública ---
  refresh(): void {
    this.load();
  }

  // --- Inicialización y estado ---
  private init(c: TableConfig<T>): void {
    this.cfg.set(c);
    this.state.set(this.restore(c));
    this.searchText.set(this.state().search);
    this.bpSub?.unsubscribe();
    this.bpSub = this.bp
      .observe(`(max-width: ${BREAKPOINT_PX[c.breakpoint] - 0.02}px)`)
      .pipe(takeUntilDestroyed(this.destroyRef))
      .subscribe((r) => this.mobile.set(r.matches));
    for (const f of c.filters) {
      if (f.type === 'boolean') this.filterOptions.update((o) => ({ ...o, [f.key]: BOOLEAN_OPTIONS }));
      else if (f.options) this.filterOptions.update((o) => ({ ...o, [f.key]: f.options! }));
      else if (f.optionsLoader) f.optionsLoader().subscribe((opts) => this.filterOptions.update((o) => ({ ...o, [f.key]: opts })));
    }
    this.load();
  }

  private key(c: TableConfig<T>): string | null {
    return c.stateKey ? `table.${c.stateKey}` : null;
  }

  /** Restaura desde PreferencesService validando cada campo contra la configuración vigente. */
  private restore(c: TableConfig<T>): TableState {
    const base: TableState = {
      search: '', filters: {}, page: 1, perPage: c.itemsPerPage,
      sort: c.defaultSort?.key ?? null, dir: c.defaultSort?.dir ?? 'asc',
    };
    const k = this.key(c);
    const saved = k ? this.prefs.get<Partial<TableState> | null>(k, null) : null;
    if (!saved || typeof saved !== 'object') return base;
    const sortable = new Set(c.columns.filter((x) => x.sortable).map((x) => x.key));
    const filters: Record<string, string> = {};
    for (const f of c.filters) {
      const v = saved.filters?.[f.key];
      if (typeof v === 'string' && v !== '') filters[f.key] = v;
    }
    return {
      search: typeof saved.search === 'string' ? saved.search.slice(0, 100) : '',
      filters,
      page: Number.isInteger(saved.page) && (saved.page as number) >= 1 ? (saved.page as number) : 1,
      perPage: c.pageSizeOptions.includes(saved.perPage as number) ? (saved.perPage as number) : base.perPage,
      sort: saved.sort && sortable.has(saved.sort) ? saved.sort : base.sort,
      dir: saved.dir === 'desc' ? 'desc' : saved.dir === 'asc' ? 'asc' : base.dir,
    };
  }

  private patch(p: Partial<TableState>): void {
    this.state.update((s) => ({ ...s, ...p }));
    const c = this.cfg();
    const k = c && this.key(c);
    if (k) this.prefs.set(k, this.state());
  }

  // --- Carga (la petición anterior se cancela al lanzar otra) ---
  private load(): void {
    const c = this.cfg();
    if (!c) return;
    const s = this.state();
    const query: ListQuery = {
      page: s.page, per_page: s.perPage, search: s.search || undefined,
      sort: s.sort ?? undefined, dir: s.sort ? s.dir : undefined, filter: s.filters,
    };
    this.sub?.unsubscribe();
    this.loading.set(true);
    this.error.set('');
    this.sub = c.loader(query).subscribe({
      next: (res) => {
        const last = Math.max(1, res.meta.last_page);
        if (this.state().page > last) {
          // La página guardada ya no existe: ir a la última válida.
          this.patch({ page: last });
          this.load();
          return;
        }
        this.rows.set(res.data);
        this.meta.set(res.meta);
        this.loading.set(false);
      },
      error: (err: unknown) => {
        this.loading.set(false);
        this.rows.set([]);
        this.error.set((err as { error?: { message?: string } })?.error?.message ?? 'Revisa tu conexión e intenta de nuevo.');
      },
    });
  }

  // --- Interacciones ---
  protected onSearchInput(v: string): void {
    this.searchText.set(v);
    // El término se persiste al instante (un refresh no pierde lo tecleado); la petición espera el debounce.
    this.patch({ search: v.trim().slice(0, 100), page: 1 });
    clearTimeout(this.searchTimer);
    this.searchTimer = setTimeout(() => this.load(), SEARCH_DEBOUNCE_MS);
  }

  protected filterValue(key: string): string | null {
    return this.state().filters[key] ?? null;
  }

  protected setFilter(key: string, v: string | number | null): void {
    const filters = { ...this.state().filters };
    if (v === null || v === '') delete filters[key];
    else filters[key] = String(v);
    this.patch({ filters, page: 1 });
    this.load();
  }

  protected clearCriteria(): void {
    clearTimeout(this.searchTimer);
    this.searchText.set('');
    this.patch({ search: '', filters: {}, page: 1 });
    this.load();
  }

  protected toggleSort(col: TableColumn<T>): void {
    const s = this.state();
    this.patch({ sort: col.key, dir: s.sort === col.key && s.dir === 'asc' ? 'desc' : 'asc', page: 1 });
    this.load();
  }

  protected goTo(page: number): void {
    const p = Math.min(Math.max(1, page), Math.max(1, this.meta().last_page));
    if (p === this.state().page) return;
    this.patch({ page: p });
    this.load();
  }

  protected setPerPage(n: number): void {
    this.patch({ perPage: n, page: 1 });
    this.load();
  }

  protected onRowClick(row: T): void {
    if (this.clickableRows()) this.rowClick.emit(row);
  }

  // --- Helpers de plantilla ---
  protected ctx(row: T) {
    return { $implicit: row, row, search: this.state().search };
  }

  protected text(col: TableColumn<T>, row: T): string {
    const v = (row as Record<string, unknown>)[col.key];
    return v === null || v === undefined || v === '' ? '—' : String(v);
  }

  protected parts(col: TableColumn<T>, row: T) {
    return highlightParts(this.text(col, row), this.state().search);
  }

  protected alignClass(col: TableColumn<T>): string {
    return col.align === 'right' ? 'text-right' : col.align === 'center' ? 'text-center' : 'text-left';
  }

  protected ariaSort(col: TableColumn<T>): 'ascending' | 'descending' | 'none' | null {
    if (!col.sortable) return null;
    const s = this.state();
    return s.sort === col.key ? (s.dir === 'asc' ? 'ascending' : 'descending') : 'none';
  }

  protected sortIcon(col: TableColumn<T>): string {
    const s = this.state();
    return s.sort !== col.key ? 'lucideArrowUpDown' : s.dir === 'asc' ? 'lucideArrowUp' : 'lucideArrowDown';
  }
}
