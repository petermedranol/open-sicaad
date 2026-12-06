import { ChangeDetectionStrategy, Component, ElementRef, OnDestroy, effect, input, output, viewChild } from '@angular/core';

type Driver = 'turnstile' | 'hcaptcha';
interface CaptchaApi {
  render(el: HTMLElement, opts: { sitekey: string; callback: (t: string) => void; 'expired-callback'?: () => void }): string;
  reset(id?: string): void;
  remove?(id: string): void;
}
const SCRIPTS: Record<Driver, string> = {
  turnstile: 'https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit',
  hcaptcha: 'https://js.hcaptcha.com/1/api.js?render=explicit',
};
const loaded = new Map<Driver, Promise<CaptchaApi>>();

function api(driver: Driver): CaptchaApi | undefined {
  return (window as unknown as Record<string, CaptchaApi | undefined>)[driver];
}

/** El script del proveedor se carga bajo demanda, solo cuando el widget aparece. */
function loadScript(driver: Driver): Promise<CaptchaApi> {
  let p = loaded.get(driver);
  if (!p) {
    p = new Promise<CaptchaApi>((resolve, reject) => {
      const existing = api(driver);
      if (existing) return resolve(existing);
      const s = document.createElement('script');
      s.src = SCRIPTS[driver];
      s.async = true;
      s.referrerPolicy = 'no-referrer';
      s.onload = () => {
        const a = api(driver);
        if (a) resolve(a);
        else reject(new Error('captcha api missing'));
      };
      s.onerror = () => {
        loaded.delete(driver);
        reject(new Error('captcha script failed'));
      };
      document.head.appendChild(s);
    });
    loaded.set(driver, p);
  }
  return p;
}

@Component({
  selector: 'app-captcha',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `<div #host aria-label="Verificación anti-bots"></div>`,
})
export class CaptchaComponent implements OnDestroy {
  readonly driver = input.required<Driver>();
  readonly siteKey = input.required<string>();
  readonly token = output<string | null>();
  private readonly host = viewChild.required<ElementRef<HTMLElement>>('host');
  private widgetId: string | null = null;
  private lib: CaptchaApi | null = null;

  constructor() {
    effect(() => {
      const driver = this.driver();
      const key = this.siteKey();
      const el = this.host().nativeElement;
      loadScript(driver)
        .then((lib) => {
          this.lib = lib;
          this.widgetId = lib.render(el, {
            sitekey: key,
            callback: (t) => this.token.emit(t),
            'expired-callback': () => this.token.emit(null),
          });
        })
        .catch(() => this.token.emit(null));
    });
  }

  reset(): void {
    this.token.emit(null);
    if (this.lib && this.widgetId !== null) this.lib.reset(this.widgetId);
  }

  ngOnDestroy(): void {
    if (this.lib && this.widgetId !== null) this.lib.remove?.(this.widgetId);
  }
}
