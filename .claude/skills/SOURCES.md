# Procedencia de las skills de terceros

Copiadas tal cual (sin modificar) para poder actualizarlas; las adaptaciones a Open SICAAD viven en las skills propias (`open-sicaad-*`).

| Skill | Origen | Commit | Licencia |
|---|---|---|---|
| `grill-me`, `grilling` | https://github.com/mattpocock/skills (`skills/productivity/`) | `f72828b` | MIT |
| `web-design-guidelines` | https://github.com/vercel-labs/agent-skills (`skills/web-design-guidelines`) | `5a37a63` (reglas: web-interface-guidelines `434b7f9`, SHA-256 `d246b026…0234` verificado) | MIT |
| `agent-browser` | https://github.com/vercel-labs/agent-browser (`skills/agent-browser`) | `3d14b7a` | Apache-2.0 |

`agent-browser` requiere el CLI: `npm i -g agent-browser@0.45.0 && agent-browser install`. Las guías detalladas las sirve el propio CLI (`agent-browser skills get core`) según la versión instalada.

Para actualizar: clonar el repo de origen en un directorio aislado, revisar el diff y copiar; actualizar el commit en esta tabla.

## Avisos de licencia

- `grill-me` y `grilling` conservan el aviso MIT de Matt Pocock. [Licencia MIT](third-party-licenses/mattpocock-skills.txt)
- `web-design-guidelines` es de Vercel. El README de la revisión indicada declara la licencia MIT y las reglas incluidas conservan el aviso MIT de Vercel Labs. [Declaración de licencia](https://github.com/vercel-labs/agent-skills/blob/5a37a6329fbad3666c3207392a6a7c0110e92efb/README.md#license) · [Licencia de las reglas](third-party-licenses/vercel-web-interface-guidelines.txt)
- `agent-browser` conserva el aviso Apache 2.0 de Vercel Inc. [Licencia Apache 2.0](third-party-licenses/vercel-agent-browser.txt)
