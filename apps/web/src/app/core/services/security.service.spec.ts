import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { SecurityService } from './security.service';

const wait = (ms = 0) => new Promise((r) => setTimeout(r, ms));

describe('SecurityService.confirmTwoFactor', () => {
  it('devuelve los códigos aunque el refresco de /api/me falle', async () => {
    TestBed.configureTestingModule({ providers: [provideHttpClient(), provideHttpClientTesting(), provideRouter([])] });
    const sec = TestBed.inject(SecurityService);
    const http = TestBed.inject(HttpTestingController);
    const p = sec.confirmTwoFactor('123456');
    http.expectOne('/api/me/two-factor/confirm').flush({ recovery_codes: ['A-1', 'B-2'] });
    const res = await p; // ya resuelto sin esperar el GET /api/me
    expect(res.recovery_codes).toEqual(['A-1', 'B-2']);
    await wait();
    http.expectOne('/api/me').flush({}, { status: 500, statusText: 'err' });
    await wait();
  });
});
