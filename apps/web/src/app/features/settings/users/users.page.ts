import { HttpErrorResponse } from '@angular/common/http';
import { ChangeDetectionStrategy, Component, TemplateRef, afterNextRender, computed, inject, signal, viewChild } from '@angular/core';
import { map } from 'rxjs';
import { ApiError } from '../../../core/models/api';
import { AuthService } from '../../../core/services/auth.service';
import { ToastService } from '../../../core/services/toast.service';
import { AuditDrawerComponent } from '../../../shared/business/audit-drawer/audit-drawer';
import { DataTableComponent } from '../../../shared/business/data-table/data-table';
import { highlightParts } from '../../../shared/business/data-table/highlight';
import { CellContext, TableBuilder, TableConfig } from '../../../shared/business/data-table/table-builder';
import { ConfirmDialogComponent } from '../../../shared/ui/confirm-dialog';
import { EnhancedSelectComponent, SelectOption } from '../../../shared/ui/enhanced-select';
import { FieldErrorComponent, FieldErrors, FormModalComponent, fieldErrorsFrom } from '../../../shared/ui/form-modal';
import { PageHeaderComponent } from '../../../shared/ui/page-header';
import { fullDateTime, relativeTime } from '../../../shared/ui/relative-time';
import { StatusBadgeComponent, StatusKind } from '../../../shared/ui/status-badge';
import { CampusOption, UserRow, UserStatus, levelRank } from './users.model';
import { UsersService } from './users.service';

type ConfirmKind = 'deactivate' | 'revoke' | 'delete';

const CONFIRM_TEXT: Record<ConfirmKind, { title: string; message: (n: string) => string; label: string }> = {
  deactivate: {
    title: 'Desactivar usuario',
    message: (n) => `¿Desactivar a ${n}? No podrá iniciar sesión y se cerrarán sus sesiones activas.`,
    label: 'Desactivar',
  },
  revoke: {
    title: 'Cerrar sesiones',
    message: (n) => `Se cerrarán todas las sesiones de ${n}. Tendrá que iniciar sesión de nuevo.`,
    label: 'Cerrar sesiones',
  },
  delete: {
    title: 'Eliminar usuario',
    message: (n) => `¿Eliminar a ${n}? Se desactivará y dejará de aparecer en la lista. Un super administrador puede restaurarlo.`,
    label: 'Eliminar',
  },
};

const STATUS_VIEW: Record<UserStatus, { kind: StatusKind; label: string }> = {
  active: { kind: 'active', label: 'Activo' },
  inactive: { kind: 'inactive', label: 'Inactivo' },
  invited: { kind: 'pending', label: 'Invitación pendiente' },
  deleted: { kind: 'inactive', label: 'Eliminado' },
};

const ERROR_BY_CODE: Record<string, string> = {
  insufficient_level: 'No tienes nivel suficiente para esta acción.',
  last_platform_admin: 'No se puede desactivar al último administrador de plataforma.',
  invitation_not_pending: 'La invitación ya no está pendiente.',
  invitation_pending: 'El usuario aún no acepta su invitación.',
};

/** Pantalla de Usuarios (spec 03). Referencia para la futura skill `open-sicaad-crud`: página + modal + servicio. */
@Component({
  selector: 'app-users-page',
  imports: [PageHeaderComponent, DataTableComponent, FormModalComponent, FieldErrorComponent, EnhancedSelectComponent, StatusBadgeComponent, ConfirmDialogComponent, AuditDrawerComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <app-page-header title="Usuarios" description="Personas con acceso a la plataforma en tu alcance.">
      <div actions class="contents">
        @if (canCreate()) {
          <button type="button" class="btn btn-primary btn-sm" data-testid="new-user" (click)="openCreate()">Nuevo usuario</button>
        }
      </div>
    </app-page-header>

    @if (config(); as c) { <app-data-table #table [config]="c" /> }

    <ng-template #nameTpl let-row="row" let-search="search">
      <div class="font-medium">@for (p of hl(row.name, search); track $index) {@if (p.match) {<mark class="rounded bg-primary/20 text-inherit">{{ p.text }}</mark>} @else {<span>{{ p.text }}</span>}}</div>
      <div class="text-xs opacity-70">@for (p of hl(row.email, search); track $index) {@if (p.match) {<mark class="rounded bg-primary/20 text-inherit">{{ p.text }}</mark>} @else {<span>{{ p.text }}</span>}}</div>
    </ng-template>
    <ng-template #campusTpl let-row="row">{{ row.campus ? row.campus.name : 'Toda la institución' }}</ng-template>
    <ng-template #statusTpl let-row="row"><app-status-badge [status]="statusView(row).kind" [label]="statusView(row).label" /></ng-template>
    <ng-template #loginTpl let-row="row">
      @if (row.last_login_at) { <span [attr.title]="full(row.last_login_at)">{{ rel(row.last_login_at) }}</span> } @else { <span class="opacity-60">Nunca</span> }
    </ng-template>
    <ng-template #createdTpl let-row="row"><span class="tabular-nums">{{ date(row.created_at) }}</span></ng-template>
    <ng-template #cardTpl let-row="row">
      <div class="font-medium">{{ row.name }}</div>
      <div class="text-sm opacity-70">{{ row.email }}</div>
      <div class="mt-1 flex flex-wrap items-center gap-2 text-sm">
        {{ row.campus ? row.campus.name : 'Toda la institución' }}
        <app-status-badge [status]="statusView(row).kind" [label]="statusView(row).label" />
      </div>
    </ng-template>

    @if (form(); as f) {
      <app-form-modal [title]="f.row ? 'Editar usuario' : 'Nuevo usuario'" [submitLabel]="f.row ? 'Guardar cambios' : 'Crear usuario'"
        [busy]="busy()" [dirty]="dirty()" [errors]="errors()" [generalError]="generalError()" (submitted)="save()" (closed)="closeForm()">
        <div>
          <label for="name" class="label text-sm font-medium">Nombre</label>
          <input id="name" name="name" class="input input-bordered w-full" autocomplete="off" [disabled]="!canEditName()" [value]="name()" (input)="name.set($any($event.target).value)" />
          <app-field-error field="name" />
        </div>
        <div>
          <label for="email" class="label text-sm font-medium">Correo electrónico</label>
          <input id="email" name="email" type="email" class="input input-bordered w-full" autocomplete="off" [disabled]="!canEditEmailCampus()" [value]="email()" (input)="email.set($any($event.target).value)" />
          <app-field-error field="email" />
        </div>
        <div>
          <label for="campus_id" class="label text-sm font-medium">Plantel</label>
          <app-enhanced-select inputId="campus_id" ariaLabel="Plantel" [options]="campusSelectOptions()" [(value)]="campusId" [disabled]="!canEditEmailCampus()"
            [clearable]="isSuperAdmin()" [placeholder]="isSuperAdmin() ? 'Toda la institución' : 'Elige un plantel'" />
          <app-field-error field="campus_id" />
        </div>
      </app-form-modal>
    }

    @if (confirm(); as c) {
      <app-confirm-dialog [title]="texts[c.kind].title" [message]="texts[c.kind].message(c.row.name)" [confirmLabel]="texts[c.kind].label"
        [danger]="true" [busy]="busy()" (confirmed)="runConfirm()" (closed)="confirm.set(null)" />
    }

    <app-audit-drawer [open]="auditOpen()" entityType="user" [entityId]="auditId()" [title]="'Historial de ' + auditName()" (closed)="auditOpen.set(false)" />
  `,
})
export class UsersPage {
  private readonly svc = inject(UsersService);
  private readonly auth = inject(AuthService);
  private readonly toast = inject(ToastService);

  private readonly nameTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('nameTpl');
  private readonly campusTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('campusTpl');
  private readonly statusTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('statusTpl');
  private readonly loginTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('loginTpl');
  private readonly createdTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('createdTpl');
  private readonly cardTpl = viewChild.required<TemplateRef<CellContext<UserRow>>>('cardTpl');
  private readonly table = viewChild<DataTableComponent<UserRow>>('table');

  protected readonly texts = CONFIRM_TEXT;
  protected readonly config = signal<TableConfig<UserRow> | null>(null);
  protected hl = highlightParts;
  protected rel = relativeTime;
  protected full = fullDateTime;
  protected date = (iso: string) => new Date(iso).toLocaleDateString('es-MX', { year: 'numeric', month: 'short', day: 'numeric' });
  protected statusView = (r: UserRow) => STATUS_VIEW[r.status];

  private readonly rank = computed(() => levelRank(this.auth.me()?.max_level?.key));
  protected readonly canCreate = computed(() => this.rank() >= 2); // operator
  protected readonly isSuperAdmin = computed(() => this.rank() >= 4);

  // Formulario
  protected readonly form = signal<{ row: UserRow | null } | null>(null);
  protected readonly name = signal('');
  protected readonly email = signal('');
  protected readonly campusId = signal<string | number | null>(null);
  private initial = { name: '', email: '', campus: null as string | number | null };
  protected readonly busy = signal(false);
  protected readonly errors = signal<FieldErrors>({});
  protected readonly generalError = signal('');
  private readonly campuses = signal<CampusOption[]>([]);
  protected readonly campusSelectOptions = computed<SelectOption[]>(() => this.campuses().map((c) => ({ value: c.id, label: c.name, description: c.code })));
  protected readonly dirty = computed(() => this.name() !== this.initial.name || this.email() !== this.initial.email || this.campusId() !== this.initial.campus);
  protected readonly canEditName = computed(() => { const f = this.form(); return !f?.row || f.row.can.edit_name; });
  protected readonly canEditEmailCampus = computed(() => { const f = this.form(); return !f?.row || f.row.can.edit_email_campus; });

  // Confirmaciones e historial
  protected readonly confirm = signal<{ kind: ConfirmKind; row: UserRow } | null>(null);
  protected readonly auditOpen = signal(false);
  protected readonly auditId = signal(0);
  protected readonly auditName = signal('');

  constructor() {
    afterNextRender(() => this.config.set(this.buildConfig()));
    this.svc.campusOptions().subscribe({ next: (c) => this.campuses.set(c), error: () => undefined });
  }

  private buildConfig(): TableConfig<UserRow> {
    const b = new TableBuilder<UserRow>()
      .withLoader((q) => this.svc.list(q))
      .addColumn({ key: 'name', label: 'Nombre', sortable: true, template: this.nameTpl() })
      .addColumn({ key: 'campus', label: 'Plantel', template: this.campusTpl() })
      .addColumn({ key: 'status', label: 'Estado', template: this.statusTpl() })
      .addColumn({ key: 'last_login_at', label: 'Último acceso', sortable: true, template: this.loginTpl() })
      .addColumn({ key: 'created_at', label: 'Alta', sortable: true, template: this.createdTpl() })
      .addAction({ id: 'edit', label: 'Editar', icon: 'lucidePencil', visible: (r) => r.can.edit_name || r.can.edit_email_campus, handler: (r) => this.openEdit(r) })
      .addAction({ id: 'history', label: 'Ver historial', icon: 'lucideHistory', handler: (r) => { this.auditId.set(r.id); this.auditName.set(r.name); this.auditOpen.set(true); } })
      .addAction({ id: 'resend', label: 'Reenviar invitación', icon: 'lucideMail', visible: (r) => r.can.resend_invitation, handler: (r) => void this.act(r, () => this.svc.resendInvitation(r.id), `Invitación reenviada a ${r.email}`) })
      .addAction({ id: 'pwreset', label: 'Enviar enlace de restablecimiento', icon: 'lucideKeyRound', visible: (r) => r.can.send_password_reset, handler: (r) => void this.act(r, () => this.svc.sendPasswordReset(r.id), `Enlace enviado a ${r.email}`) })
      .addAction({ id: 'reactivate', label: 'Reactivar', icon: 'lucideCircleCheck', visible: (r) => r.can.reactivate, handler: (r) => void this.act(r, () => this.svc.reactivate(r.id), `${r.name} fue reactivado`) })
      .addAction({ id: 'restore', label: 'Restaurar', icon: 'lucideRefreshCw', visible: (r) => r.can.restore, handler: (r) => void this.act(r, () => this.svc.restore(r.id), `${r.name} fue restaurado`) })
      .addAction({ id: 'revoke', label: 'Cerrar sesiones', icon: 'lucideLogOut', danger: true, visible: (r) => r.can.revoke_sessions, handler: (r) => this.confirm.set({ kind: 'revoke', row: r }) })
      .addAction({ id: 'deactivate', label: 'Desactivar', icon: 'lucideCircleOff', danger: true, visible: (r) => r.can.deactivate, handler: (r) => this.confirm.set({ kind: 'deactivate', row: r }) })
      .addAction({ id: 'delete', label: 'Eliminar', icon: 'lucideTrash2', danger: true, visible: (r) => r.can.delete, handler: (r) => this.confirm.set({ kind: 'delete', row: r }) })
      .addFilter({
        key: 'status', label: 'Estado', type: 'select',
        options: [
          { value: 'active', label: 'Activo' }, { value: 'inactive', label: 'Inactivo' }, { value: 'invited', label: 'Invitación pendiente' },
          ...(this.isSuperAdmin() ? [{ value: 'deleted', label: 'Eliminados' }] : []),
        ],
      });
    if (this.isSuperAdmin()) {
      b.addFilter({ key: 'campus_id', label: 'Plantel', type: 'select', optionsLoader: () => this.svc.campusOptions().pipe(map((cs) => cs.map((c) => ({ value: c.id, label: c.name, description: c.code })))) });
    }
    return b
      .withSearch('Buscar por nombre o correo…')
      .withPagination({ itemsPerPage: 5, options: [5, 10, 25, 50] })
      .withDefaultSort('name', 'asc')
      .withStateKey('settings.users')
      .withMobileCard(this.cardTpl())
      .withRowLabel((r) => r.name)
      .withEmptyState({ title: 'Aún no hay usuarios', description: this.canCreate() ? 'Crea el primero con “Nuevo usuario”.' : undefined })
      .build();
  }

  // --- Formulario ---
  protected openCreate(): void {
    this.setForm(null, '', '', this.isSuperAdmin() ? null : (this.auth.me()?.campus?.id ?? null));
  }

  protected openEdit(row: UserRow): void {
    this.setForm(row, row.name, row.email, row.campus?.id ?? null);
  }

  private setForm(row: UserRow | null, name: string, email: string, campus: number | null): void {
    this.name.set(name);
    this.email.set(email);
    this.campusId.set(campus);
    this.initial = { name, email, campus };
    this.errors.set({});
    this.generalError.set('');
    this.form.set({ row });
  }

  protected closeForm(): void {
    this.form.set(null);
  }

  protected async save(): Promise<void> {
    const f = this.form();
    if (!f || this.busy()) return;
    this.busy.set(true);
    this.errors.set({});
    this.generalError.set('');
    try {
      const campus = this.campusId() === null ? null : Number(this.campusId());
      if (!f.row) {
        const u = await this.svc.create({ name: this.name().trim(), email: this.email().trim(), campus_id: campus });
        this.toast.success(`Se envió la invitación a ${u.email}`);
      } else {
        const body: { name?: string; email?: string; campus_id?: number | null } = {};
        if (f.row.can.edit_name) body.name = this.name().trim();
        if (f.row.can.edit_email_campus) { body.email = this.email().trim(); body.campus_id = campus; }
        await this.svc.update(f.row.id, body);
        this.toast.success('Cambios guardados');
      }
      this.form.set(null);
      this.table()?.refresh();
    } catch (err) {
      this.handleFormError(err);
    } finally {
      this.busy.set(false);
    }
  }

  private handleFormError(err: unknown): void {
    if (err instanceof HttpErrorResponse && err.status === 422) {
      const fe = fieldErrorsFrom(err);
      if (Object.keys(fe).length) this.errors.set(fe);
      else this.generalError.set((err.error as ApiError)?.message ?? 'Revisa los datos e intenta de nuevo.');
      return;
    }
    this.generalError.set(this.messageFor(err));
  }

  // --- Acciones de fila ---
  protected async runConfirm(): Promise<void> {
    const c = this.confirm();
    if (!c || this.busy()) return;
    this.busy.set(true);
    try {
      if (c.kind === 'deactivate') await this.svc.deactivate(c.row.id);
      else if (c.kind === 'revoke') await this.svc.revokeSessions(c.row.id);
      else await this.svc.remove(c.row.id);
      this.toast.success({ deactivate: `${c.row.name} fue desactivado`, revoke: `Se cerraron las sesiones de ${c.row.name}`, delete: `${c.row.name} fue eliminado` }[c.kind]);
    } catch (err) {
      this.toast.error(this.messageFor(err));
    } finally {
      this.busy.set(false);
      this.confirm.set(null);
      this.table()?.refresh(); // el estado del servidor manda (puede haber cambiado `can`)
    }
  }

  private async act(row: UserRow, call: () => Promise<unknown>, ok: string): Promise<void> {
    try {
      await call();
      this.toast.success(ok);
    } catch (err) {
      this.toast.error(this.messageFor(err));
    } finally {
      this.table()?.refresh();
    }
  }

  private messageFor(err: unknown): string {
    if (err instanceof HttpErrorResponse) {
      const body = (err.error ?? {}) as ApiError;
      if (body.code && ERROR_BY_CODE[body.code]) return ERROR_BY_CODE[body.code];
      if (err.status === 403) return 'No tienes permiso para esta acción.';
      if (err.status === 404) return 'El usuario ya no existe o está fuera de tu alcance.';
      if (body.message) return body.message;
    }
    return 'No se pudo completar la acción. Intenta de nuevo.';
  }
}
