import { ChangeDetectionStrategy, Component, ElementRef, input, model, viewChildren } from '@angular/core';

/** Código de 6 dígitos en casillas; admite pegar el código completo y navegar con flechas/backspace. */
@Component({
  selector: 'app-otp-input',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="flex gap-2 justify-center" role="group" [attr.aria-label]="label()">
      @for (i of slots; track i) {
        <input
          #box
          type="text"
          inputmode="numeric"
          maxlength="1"
          class="input input-bordered w-11 h-12 text-center text-lg px-0"
          [value]="value()[i] ?? ''"
          [attr.aria-label]="'Dígito ' + (i + 1)"
          [attr.autocomplete]="i === 0 ? 'one-time-code' : 'off'"
          (input)="onInput(i, $event)"
          (keydown)="onKey(i, $event)"
          (paste)="onPaste($event)"
        />
      }
    </div>
  `,
})
export class OtpInputComponent {
  readonly value = model('');
  readonly label = input('Código de verificación');
  protected readonly slots = [0, 1, 2, 3, 4, 5];
  private readonly boxes = viewChildren<ElementRef<HTMLInputElement>>('box');

  focus(): void {
    this.boxes()[0]?.nativeElement.focus();
  }

  protected onInput(i: number, e: Event): void {
    const el = e.target as HTMLInputElement;
    const digit = el.value.replace(/\D/g, '').slice(-1);
    el.value = digit;
    const chars = this.value().padEnd(6, ' ').split('');
    chars[i] = digit || ' ';
    this.value.set(chars.join('').replace(/\s+$/, '').replace(/ /g, ''));
    if (digit && i < 5) this.boxes()[i + 1]?.nativeElement.focus();
  }

  protected onKey(i: number, e: KeyboardEvent): void {
    const b = this.boxes();
    if (e.key === 'Backspace' && !(e.target as HTMLInputElement).value && i > 0) b[i - 1]?.nativeElement.focus();
    if (e.key === 'ArrowLeft' && i > 0) b[i - 1]?.nativeElement.focus();
    if (e.key === 'ArrowRight' && i < 5) b[i + 1]?.nativeElement.focus();
  }

  protected onPaste(e: ClipboardEvent): void {
    const digits = (e.clipboardData?.getData('text') ?? '').replace(/\D/g, '').slice(0, 6);
    if (!digits) return;
    e.preventDefault();
    this.value.set(digits);
    this.boxes()[Math.min(digits.length, 5)]?.nativeElement.focus();
  }
}
