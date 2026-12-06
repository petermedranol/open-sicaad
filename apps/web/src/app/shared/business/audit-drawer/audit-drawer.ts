import { A11yModule } from '@angular/cdk/a11y';
import { HttpClient } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, DestroyRef, effect, inject, input, output, signal, untracked } from '@angular/core';
import { NgIcon } from '@ng-icons/core';
import { firstValueFrom } from 'rxjs';
import { ListMeta, ListResponse, toHttpParams } from '../../../core/models/list';
import { ApiConfigService } from '../../../core/services/api-config.service';
import { LoadingComponent } from '../../ui/loading';
import { relativeTime, fullDateTime } from '../../ui/relative-time';

/** Fila de GET /api/audit/{type}/{id}: `changes` = `{ campo: [antes, después] }`. */
export interface AuditEntry {
  id: number;
  action: string;
  changes: Record<string, [unknown, unknown]> | null;
  actor: { id: number; name: string } | null;
  created_at: string;
}

const PER_PAGE = 10;
const ACTIONS: Record<string, string> = {
  created: 'Creado', updated: 'Actualizado', deleted: 'Eliminado', restored: 'Restaurado',
  activated: 'Reactivado', deactivated: 'Desactivado', invited: 'Invitación enviada',
};

/**
 * Panel lateral "Historial" de un registro. Único componente compartido que hace peticiones por su cuenta
 * (GET /api/audit/{entityType}/{entityId}, contrato de listas, "Cargar más").
 */
@Component({
  selector: 'app-audit-drawer',
  imports: [A11yModule, NgIcon, LoadingComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @if (open()) {
      <div class="fixed inset-0 z-50" role="dialog" aria-modal="true" aria-labelledby="audit-title">
        <div class="absolute inset-0 bg-black/40" aria-hidden="true" (click)="closed.emit()"></div>
        <aside class="surface-card absolute right-0 top-0 flex h-full w-full max-w-md flex-col rounded-none" cdkTrapFocus [cdkTrapFocusAutoCapture]="true">
          <header class="flex items-center justify-between border-b border-line p-4">
            <h2 id="audit-title" class="flex items-center gap-2 font-medium"><ng-icon name="lucideHistory" size="18" aria-hidden="true" /> {{ title() }}</h2>
            <button type="button" class="btn btn-ghost btn-sm btn-square" aria-label="Cerrar historial" (click)="closed.emit()"><ng-icon name="lucideX" size="18" aria-hidden="true" /></button>
          </header>
          <div class="flex-1 overflow-y-auto p-4">
            @if (error()) {
              <div class="alert alert-soft alert-error" role="alert"><span>{{ error() }}</span>
                <button type="button" class="btn btn-sm" (click)="reload()">Reintentar</button></div>
            } @else if (!loading() && !entries().length) {
              <p class="py-8 text-center text-sm opacity-70" data-testid="audit-empty">Aún no hay movimientos registrados.</p>
            }
            <ol class="flex flex-col gap-3">
              @for (e of entries(); track e.id) {
                <li class="rounded-lg border border-line p-3" data-testid="audit-entry">
                  <div class="flex items-baseline justify-between gap-2">
                    <span class="font-medium">{{ actionLabel(e.action) }}</span>
                    <time class="text-xs opacity-60" [attr.datetime]="e.created_at" [attr.title]="full(e.created_at)">{{ rel(e.created_at) }}</time>
                  </div>
                  <p class="text-xs opacity-70">{{ e.actor ? 'Por ' + e.actor.name : 'Por el sistema' }}</p>
                  @if (changeList(e).length) {
                    <ul class="mt-2 space-y-1 text-sm">
                      @for (c of changeList(e); track c.field) {
                        <li><span class="opacity-70">{{ c.field }}:</span> <span class="line-through opacity-60">{{ c.before }}</span> → <span class="font-medium">{{ c.after }}</span></li>
                      }
                    </ul>
                  }
                </li>
              }
            </ol>
            @if (loading()) { <div class="py-3 text-center"><app-loading /></div> }
            @if (!loading() && hasMore()) {
              <button type="button" class="btn btn-sm btn-outline mt-3 w-full" data-testid="audit-more" (click)="more()">Cargar más</button>
            }
          </div>
        </aside>
      </div>
    }
  `,
})
export class AuditDrawerComponent {
  private readonly http = inject(HttpClient);
  private readonly api = inject(ApiConfigService);

  readonly open = input(false);
  readonly entityType = input.required<string>();
  readonly entityId = input.required<string | number>();
  readonly title = input('Historial');
  readonly closed = output<void>();

  readonly entries = signal<AuditEntry[]>([]);
  readonly meta = signal<ListMeta | null>(null);
  readonly loading = signal(false);
  readonly error = signal('');
  protected rel = relativeTime;
  protected full = fullDateTime;
  private seq = 0;

  constructor() {
    // Escape cierra aunque el foco se haya perdido (p. ej. al desaparecer "Cargar más").
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape' && this.open()) this.closed.emit(); };
    document.addEventListener('keydown', onKey);
    inject(DestroyRef).onDestroy(() => document.removeEventListener('keydown', onKey));
    effect(() => {
      if (!this.open()) return;
      this.entityType();
      this.entityId();
      untracked(() => this.reload());
    });
  }

  protected hasMore(): boolean {
    const m = this.meta();
    return !!m && m.page < m.last_page;
  }

  reload(): void {
    this.entries.set([]);
    this.meta.set(null);
    void this.fetch(1);
  }

  protected more(): void {
    const m = this.meta();
    if (m) void this.fetch(m.page + 1);
  }

  private async fetch(page: number): Promise<void> {
    const my = ++this.seq;
    this.loading.set(true);
    this.error.set('');
    try {
      const url = this.api.url(`/api/audit/${encodeURIComponent(this.entityType())}/${encodeURIComponent(String(this.entityId()))}`);
      const res = await firstValueFrom(this.http.get<ListResponse<AuditEntry>>(url, { params: toHttpParams({ page, per_page: PER_PAGE }) }));
      if (my !== this.seq) return;
      this.entries.update((cur) => [...cur, ...res.data]);
      this.meta.set(res.meta);
    } catch {
      if (my === this.seq) this.error.set('No se pudo cargar el historial.');
    } finally {
      if (my === this.seq) this.loading.set(false);
    }
  }

  protected actionLabel(a: string): string {
    return ACTIONS[a] ?? a;
  }

  protected changeList(e: AuditEntry): { field: string; before: string; after: string }[] {
    return Object.entries(e.changes ?? {}).map(([field, [b, a]]) => ({ field, before: show(b), after: show(a) }));
  }
}

const show = (v: unknown): string => (v === null || v === undefined || v === '' ? '—' : typeof v === 'object' ? JSON.stringify(v) : String(v));
