import { DOCUMENT } from '@angular/common';
import { Injectable, effect, inject } from '@angular/core';
import { PreferencesService } from './preferences.service';

export type ThemeName = 'open-sicaad' | 'open-sicaad-dark';

@Injectable({ providedIn: 'root' })
export class ThemeService {
  private readonly doc = inject(DOCUMENT);
  private readonly prefs = inject(PreferencesService);

  constructor() {
    // El tema vive en PreferencesService (clave `theme`); aquí solo se aplica al <html>.
    effect(() => this.doc.documentElement.setAttribute('data-theme', this.theme()));
  }

  theme(): ThemeName {
    return this.prefs.get<string>('theme', 'open-sicaad') === 'open-sicaad-dark' ? 'open-sicaad-dark' : 'open-sicaad';
  }

  isDark(): boolean {
    return this.theme() === 'open-sicaad-dark';
  }

  toggle(): void {
    this.set(this.isDark() ? 'open-sicaad' : 'open-sicaad-dark');
  }

  set(theme: ThemeName): void {
    this.prefs.set('theme', theme);
  }
}
