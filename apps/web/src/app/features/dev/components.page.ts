import { ChangeDetectionStrategy, Component, afterNextRender, computed, signal, viewChild, TemplateRef } from '@angular/core';
import { Observable, delay, of } from 'rxjs';
import { ListQuery, ListResponse } from '../../core/models/list';
import { AuditDrawerComponent } from '../../shared/business/audit-drawer/audit-drawer';
import { DataTableComponent } from '../../shared/business/data-table/data-table';
import { CellContext, TableBuilder, TableConfig } from '../../shared/business/data-table/table-builder';
import { EnhancedSelectComponent, SelectOption } from '../../shared/ui/enhanced-select';
import { FieldErrorComponent, FieldErrors, FormModalComponent } from '../../shared/ui/form-modal';
import { PageHeaderComponent } from '../../shared/ui/page-header';
import { StatusBadgeComponent } from '../../shared/ui/status-badge';

interface Row {
  id: number;
  name: string;
  email: string;
  campus: string;
  active: boolean;
}

const CAMPUSES = ['Plantel Norte', 'Plantel Sur', 'Plantel Centro', 'Plantel Este', 'Plantel Oeste', 'Plantel Poniente', 'Plantel Oriente'];
const NAMES = ['Ana', 'Luis', 'Sofía', 'Mario', 'Elena', 'Jorge', 'Lucía', 'Pablo', 'Marta', 'Diego', 'Rosa', 'Iván'];
const LAST = ['Gómez', 'Ortega', 'Pérez', 'Rivera', 'Núñez', 'Salazar', 'Cruz'];
/** 57 filas para probar paginación y búsqueda. */
const ROWS: Row[] = Array.from({ length: 57 }, (_, i) => {
  const name = `${NAMES[i % NAMES.length]} ${LAST[(i * 3) % LAST.length]} ${i + 1}`;
  return { id: i + 1, name, email: `usuario${i + 1}@example.org`, campus: CAMPUSES[i % CAMPUSES.length], active: i % 4 !== 0 };
});

const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** Loader mock con el contrato de listas (todo "en el servidor": búsqueda, filtros, orden, páginas). */
export function mockListLoader(q: ListQuery): Observable<ListResponse<Row>> {
  let rows = ROWS;
  const search = fold(q.search ?? '');
  if (search) rows = rows.filter((r) => fold(r.name).includes(search) || fold(r.email).includes(search));
  if (q.filter?.['active'] === 'true' || q.filter?.['active'] === 'false') rows = rows.filter((r) => String(r.active) === q.filter!['active']);
  if (q.filter?.['campus']) rows = rows.filter((r) => r.campus === q.filter!['campus']);
  if (q.sort) {
    const k = q.sort as keyof Row;
    const dir = q.dir === 'desc' ? -1 : 1;
    rows = [...rows].sort((a, b) => String(a[k]).localeCompare(String(b[k]), 'es', { numeric: true }) * dir);
  }
  const last = Math.max(1, Math.ceil(rows.length / q.per_page));
  const page = Math.min(q.page, last);
  return of({
    data: rows.slice((page - 1) * q.per_page, page * q.per_page),
    meta: { page: q.page, per_page: q.per_page, total: rows.length, last_page: last },
  }).pipe(delay(150));
}

/** Página de muestra (solo configuración `mock`): cada componente compartido en uso. */
@Component({
  selector: 'app-dev-components-page',
  imports: [PageHeaderComponent, DataTableComponent, EnhancedSelectComponent, FormModalComponent, FieldErrorComponent, StatusBadgeComponent, AuditDrawerComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main class="min-h-screen bg-base-200 p-4 sm:p-6">
      <app-page-header title="Componentes compartidos" description="Página de muestra (solo build mock).">
        <div actions class="contents">
          <button type="button" class="btn btn-sm" (click)="theme()">Alternar tema</button>
          <button type="button" class="btn btn-primary btn-sm" data-testid="open-form" (click)="formOpen.set(true)">Nuevo usuario</button>
        </div>
      </app-page-header>

      <div class="grid gap-4 xl:grid-cols-3">
        <section class="surface-card p-5 xl:col-span-3" aria-labelledby="dt-title">
          <h2 id="dt-title" class="mb-3 font-medium">Tabla de datos (57 filas)</h2>
          @if (config(); as c) { <app-data-table #table [config]="c" [clickableRows]="true" (rowClick)="lastClick.set($event.name)" /> }
          <p class="mt-2 text-sm opacity-70" data-testid="last-click">{{ lastClick() ? 'Fila: ' + lastClick() : '' }}</p>
        </section>

        <section class="surface-card p-5" aria-labelledby="es1">
          <h2 id="es1" class="mb-3 font-medium">Select con búsqueda</h2>
          <app-enhanced-select inputId="demo-campus" ariaLabel="Plantel" [options]="campusOptions" [(value)]="campus" [clearable]="true" placeholder="Elige un plantel" />
          <p class="mt-2 text-sm opacity-70" data-testid="campus-value">{{ campus() ?? '—' }}</p>
        </section>
        <section class="surface-card p-5" aria-labelledby="es2">
          <h2 id="es2" class="mb-3 font-medium">Select múltiple</h2>
          <app-enhanced-select inputId="demo-multi" ariaLabel="Planteles" [options]="campusOptions" [multiple]="true" [(values)]="multi" placeholder="Elige planteles" />
          <p class="mt-2 text-sm opacity-70" data-testid="multi-value">{{ multi().join(', ') || '—' }}</p>
        </section>
        <section class="surface-card p-5" aria-labelledby="es3">
          <h2 id="es3" class="mb-3 font-medium">Select asíncrono</h2>
          <app-enhanced-select inputId="demo-async" ariaLabel="Persona" [optionsLoader]="people" [(value)]="person" placeholder="Busca una persona" />
        </section>

        <section class="surface-card p-5" aria-labelledby="sb">
          <h2 id="sb" class="mb-3 font-medium">Insignias de estado</h2>
          <div class="flex flex-wrap gap-2"><app-status-badge status="active" /><app-status-badge status="inactive" /><app-status-badge status="pending" label="Invitado" /></div>
        </section>
      </div>

      <ng-template #statusTpl let-row="row"><app-status-badge [status]="row.active ? 'active' : 'inactive'" /></ng-template>
      <ng-template #cardTpl let-row="row">
        <div class="font-medium">{{ row.name }}</div>
        <div class="text-sm opacity-70">{{ row.email }}</div>
        <div class="mt-1 flex items-center gap-2 text-sm">{{ row.campus }} <app-status-badge [status]="row.active ? 'active' : 'inactive'" /></div>
      </ng-template>

      @if (formOpen()) {
        <app-form-modal title="Nuevo usuario" description="Demostración del modal de formulario." [dirty]="name().length > 0 || email().length > 0"
          [busy]="busy()" [errors]="errors()" (submitted)="submit()" (closed)="closeForm()">
          <div>
            <label for="name" class="label text-sm font-medium">Nombre</label>
            <input id="name" name="name" class="input input-bordered w-full" [value]="name()" (input)="name.set($any($event.target).value)" />
            <app-field-error field="name" />
          </div>
          <div>
            <label for="email" class="label text-sm font-medium">Correo electrónico</label>
            <input id="email" name="email" type="email" class="input input-bordered w-full" [value]="email()" (input)="email.set($any($event.target).value)" />
            <app-field-error field="email" />
          </div>
        </app-form-modal>
      }

      <app-audit-drawer [open]="auditOpen()" entityType="user" [entityId]="auditId()" (closed)="auditOpen.set(false)" />
    </main>
  `,
})
export class DevComponentsPage {
  private readonly statusTpl = viewChild.required<TemplateRef<CellContext<Row>>>('statusTpl');
  private readonly cardTpl = viewChild.required<TemplateRef<CellContext<Row>>>('cardTpl');
  private readonly table = viewChild<DataTableComponent<Row>>('table');

  protected readonly config = signal<TableConfig<Row> | null>(null);
  protected readonly lastClick = signal('');
  protected readonly campusOptions: SelectOption[] = CAMPUSES.map((c) => ({ value: c, label: c }));
  protected readonly campus = signal<string | number | null>(null);
  protected readonly multi = signal<(string | number)[]>([]);
  protected readonly person = signal<string | number | null>(null);
  protected readonly people = (search: string): Observable<SelectOption[]> =>
    of(ROWS.filter((r) => fold(r.name).includes(fold(search))).slice(0, 8).map((r) => ({ value: r.id, label: r.name, description: r.email }))).pipe(delay(200));

  protected readonly formOpen = signal(false);
  protected readonly name = signal('');
  protected readonly email = signal('');
  protected readonly busy = signal(false);
  protected readonly errors = signal<FieldErrors>({});
  protected readonly auditOpen = signal(false);
  protected readonly auditId = signal<number>(1);
  protected readonly hasTable = computed(() => !!this.table());

  constructor() {
    afterNextRender(() => {
      this.config.set(
        new TableBuilder<Row>()
          .withLoader(mockListLoader)
          .addColumn({ key: 'name', label: 'Nombre', sortable: true, highlight: true })
          .addColumn({ key: 'email', label: 'Correo', sortable: true, highlight: true })
          .addColumn({ key: 'campus', label: 'Plantel', sortable: true })
          .addColumn({ key: 'active', label: 'Estado', template: this.statusTpl() })
          .addAction({ id: 'edit', label: 'Editar', icon: 'lucidePencil', handler: (r) => this.lastClick.set(`Editar ${r.name}`) })
          .addAction({ id: 'history', label: 'Historial', icon: 'lucideHistory', handler: (r) => { this.auditId.set(r.id); this.auditOpen.set(true); } })
          .addAction({ id: 'deactivate', label: 'Desactivar', icon: 'lucideCircleOff', danger: true, visible: (r) => r.active, handler: (r) => this.lastClick.set(`Desactivar ${r.name}`) })
          .addFilter({ key: 'active', label: 'Estado', type: 'boolean' })
          .addFilter({ key: 'campus', label: 'Plantel', type: 'select', options: this.campusOptions })
          .withSearch('Buscar por nombre o correo')
          .withPagination({ itemsPerPage: 5, options: [5, 10, 25, 50] })
          .withDefaultSort('name', 'asc')
          .withStateKey('dev.components')
          .withMobileCard(this.cardTpl())
          .withBreakpoint('md')
          .withRowLabel((r) => r.name)
          .withEmptyState({ title: 'Aún no hay usuarios', description: 'Crea el primero.' })
          .build(),
      );
    });
  }

  protected theme(): void {
    const el = document.documentElement;
    el.setAttribute('data-theme', el.getAttribute('data-theme') === 'open-sicaad-dark' ? 'open-sicaad' : 'open-sicaad-dark');
  }

  protected submit(): void {
    this.busy.set(true);
    // Demo: el "servidor" responde 422 por campo.
    setTimeout(() => {
      this.busy.set(false);
      this.errors.set({ email: ['El correo ya está registrado.'], name: ['El nombre es obligatorio.'] });
    }, 200);
  }

  protected closeForm(): void {
    this.formOpen.set(false);
    this.name.set('');
    this.email.set('');
    this.errors.set({});
  }
}
