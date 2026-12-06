import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable, firstValueFrom } from 'rxjs';
import { ListQuery, ListResponse, toHttpParams } from '../../../core/models/list';
import { ApiConfigService } from '../../../core/services/api-config.service';
import { CampusOption, UserInput, UserRow } from './users.model';

/** Un método por endpoint de la spec 03 (contrato HTTP). */
@Injectable({ providedIn: 'root' })
export class UsersService {
  private readonly http = inject(HttpClient);
  private readonly api = inject(ApiConfigService);
  private readonly base = () => this.api.url('/api/users');

  list(q: ListQuery): Observable<ListResponse<UserRow>> {
    return this.http.get<ListResponse<UserRow>>(this.base(), { params: toHttpParams(q) });
  }

  async get(id: number): Promise<UserRow> {
    return (await firstValueFrom(this.http.get<{ user: UserRow }>(`${this.base()}/${id}`))).user;
  }

  async create(input: UserInput): Promise<UserRow> {
    return (await firstValueFrom(this.http.post<{ user: UserRow }>(this.base(), input))).user;
  }

  async update(id: number, input: Partial<UserInput>): Promise<UserRow> {
    return (await firstValueFrom(this.http.put<{ user: UserRow }>(`${this.base()}/${id}`, input))).user;
  }

  async deactivate(id: number): Promise<UserRow> {
    return (await firstValueFrom(this.http.post<{ user: UserRow }>(`${this.base()}/${id}/deactivate`, {}))).user;
  }

  async reactivate(id: number): Promise<UserRow> {
    return (await firstValueFrom(this.http.post<{ user: UserRow }>(`${this.base()}/${id}/reactivate`, {}))).user;
  }

  resendInvitation(id: number): Promise<unknown> {
    return firstValueFrom(this.http.post(`${this.base()}/${id}/invitation`, {}));
  }

  sendPasswordReset(id: number): Promise<unknown> {
    return firstValueFrom(this.http.post(`${this.base()}/${id}/password-reset`, {}));
  }

  revokeSessions(id: number): Promise<unknown> {
    return firstValueFrom(this.http.delete(`${this.base()}/${id}/sessions`));
  }

  remove(id: number): Promise<unknown> {
    return firstValueFrom(this.http.delete(`${this.base()}/${id}`));
  }

  async restore(id: number): Promise<UserRow> {
    return (await firstValueFrom(this.http.post<{ user: UserRow }>(`${this.base()}/${id}/restore`, {}))).user;
  }

  campusOptions(): Observable<CampusOption[]> {
    return this.http.get<CampusOption[]>(this.api.url('/api/campuses/options'));
  }
}
