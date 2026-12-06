import { of } from 'rxjs';
import { TableBuilder } from './table-builder';

interface R { id: number; name: string }
const loader = () => of({ data: [], meta: { page: 1, per_page: 5, total: 0, last_page: 1 } });

describe('TableBuilder', () => {
  it('compone la configuración con valores por defecto del contrato (5 filas; 5/10/25/50)', () => {
    const c = new TableBuilder<R>().withLoader(loader).addColumn({ key: 'name', label: 'Nombre' }).build();
    expect(c.itemsPerPage).toBe(5);
    expect(c.pageSizeOptions).toEqual([5, 10, 25, 50]);
    expect(c.breakpoint).toBe('md');
    expect(c.rowLabel({ id: 1, name: 'Ana' })).toBe('Ana'); // primera columna
  });

  it('API fluida: columnas, acciones, filtros, búsqueda, orden, estado y vacío', () => {
    const handler = vi.fn();
    const c = new TableBuilder<R>()
      .withLoader(loader)
      .addColumn({ key: 'name', label: 'Nombre', sortable: true, highlight: true })
      .addColumn({ key: 'id', label: 'Id', align: 'right', width: '4rem' })
      .addAction({ id: 'edit', label: 'Editar', icon: 'lucidePencil', handler })
      .addAction({ id: 'del', label: 'Borrar', icon: 'lucideTrash2', danger: true, visible: (r) => r.id > 1, handler })
      .addFilter({ key: 'active', label: 'Estado', type: 'boolean' })
      .withSearch('Buscar')
      .withPagination({ itemsPerPage: 10, options: [10, 20] })
      .withDefaultSort('name', 'desc')
      .withStateKey('users.list')
      .withBreakpoint('lg')
      .withEmptyState({ title: 'Vacío', description: 'x' })
      .withRowLabel((r) => `Fila ${r.id}`)
      .build();
    expect(c.columns.map((x) => x.key)).toEqual(['name', 'id']);
    expect(c.actions[1].visible!({ id: 1, name: 'a' })).toBe(false);
    expect(c.filters[0].type).toBe('boolean');
    expect(c.searchPlaceholder).toBe('Buscar');
    expect(c.itemsPerPage).toBe(10);
    expect(c.pageSizeOptions).toEqual([10, 20]);
    expect(c.defaultSort).toEqual({ key: 'name', dir: 'desc' });
    expect(c.stateKey).toBe('users.list');
    expect(c.breakpoint).toBe('lg');
    expect(c.emptyState.title).toBe('Vacío');
    expect(c.rowLabel({ id: 7, name: 'x' })).toBe('Fila 7');
  });

  it('exige al menos una columna y el tamaño inicial queda entre las opciones', () => {
    expect(() => new TableBuilder<R>().withLoader(loader).build()).toThrow();
    const c = new TableBuilder<R>().withLoader(loader).addColumn({ key: 'id', label: 'Id' }).withPagination({ itemsPerPage: 7 }).build();
    expect(c.pageSizeOptions).toContain(7);
  });
});
