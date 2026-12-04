# Contrato de personalización de Ryotunes Omni

Esta propuesta fija los límites de compatibilidad de la personalización UI de Omni para revisión compartida en W63. No convierte las claves de almacenamiento local ni las variables CSS internas en API pública, ni decide por sí sola el contrato del cliente Linux.

## Dominios y propietarios

| Dominio | Qué controla | Persistencia actual |
| --- | --- | --- |
| Skin y tokens visuales | Paletas, tipografía y otros tokens descritos por el formato común de skins. No define navegación, densidad, composición de páginas ni estado del reproductor. | `ryotunes:skin`: ID de skin incluida o manifiesto importado. |
| Preferencias de interfaz y comportamiento | `themeMode`, `uiDensity`, `tabbedPlayer`, `openPlayerOnPlay`, `lowResourceMode` y `singleKeyShortcuts`. Los presets son combinaciones nombradas de densidad y modo tabulado; no constituyen un segundo formato persistido. | `ryotunes:appearance`, actualmente JSON sin número de versión explícito. |
| Escala de interfaz | Zoom del WebView. No cambia tokens ni densidad, y no es escala DPI de Windows. | Ajuste de host `ui_scale`. |
| Estado de producto | Cuenta, cola, reproducción y datos de usuario. No forma parte de la skin ni del contrato de preferencias visuales. | Lo administra el host correspondiente; no se serializa en `ryotunes:appearance`. |

Los nombres de claves de `localStorage`, el objeto reactivo `appearance` y las variables CSS `--ryo-*` son detalles internos. Los consumidores no deben depender de ellos fuera del frontend.

## Contrato de skins

- El manifiesto intercambiable es `skin.json`, definido por [`skins/skin.schema.json`](../../skins/skin.schema.json) y explicado en [`SKINS.md`](../SKINS.md).
- `format: 1` es la versión vigente. El parser de Omni acepta únicamente esa versión y valida las paletas, el contraste y las familias tipográficas.
- En Windows, Omni aplica los roles de color y `type.display`, `type.ui` y `type.mono`. La existencia de otros campos en el formato común no implica que el adaptador Windows los aplique; la cobertura actual está en [`SKINS.md`](../SKINS.md#windows-import).
- Una skin afecta la presentación, no el layout, los ajustes de interfaz ni el estado de cuenta/reproducción. La selección de skin y el manifiesto importado se guardan aparte de `ryotunes:appearance`.
- La skin `Paper` es el fallback. Un manifiesto importado inválido se rechaza y Settings restaura Paper; un manifiesto guardado inválido se descarta al iniciar sin bloquear la app.

## Reglas de compatibilidad y evolución

1. No cambiar el significado, los tipos ni las reglas de validación de campos existentes bajo `format: 1`.
2. No añadir a v1 campos que cambien la apariencia aplicada o su interpretación. Ese cambio requiere una versión nueva del formato, actualización de schema, parser, documentación y fixtures.
3. Una versión nueva debe definir conversión explícita desde los formatos anteriores a un modelo interno normalizado. Validar antes de aplicar; no ejecutar contenido del manifiesto como código.
4. Un lector que no soporte una versión debe rechazarla de forma controlada y usar el fallback; no reinterpretar ni reescribir silenciosamente el origen.
5. La cobertura de cada host se documenta por separado. Un campo válido en el formato común no implica paridad de implementación entre Windows, Linux y otros hosts.

## Evolución de preferencias locales

`ryotunes:appearance` no tiene actualmente un envelope/version explícito. `initAppearance` restaura solo propiedades y valores reconocidos, mantiene defaults para valores ausentes o inválidos y admite una migración heredada de la clave `appearance`. `ryotunes:skin` guarda por separado el ID de una skin incluida o el texto original de una importada; al restaurarla, Omni vuelve a parsear el manifiesto.

Si una futura modificación rompe la forma persistida de preferencias:

- tratar el objeto actual sin versión como formato legado inicial;
- introducir un campo entero de versión y una migración explícita por cada formato soportado;
- migrar y validar antes de aplicar; mantener los defaults para campos nuevos;
- no borrar ni reemplazar datos de una versión futura desconocida;
- cubrir con tests la migración del estado anterior, datos inválidos, valores ausentes y persistencia posterior.

Estas reglas describen el contrato de evolución; no afirman que exista hoy un migrador versionado para `ryotunes:appearance`.

## Cambios que requieren revisión

Un cambio al schema, a la semántica de un token, al conjunto de propiedades persistidas o a una migración debe actualizar este contrato y la referencia del formato correspondiente. Si también modifica un contrato compartido con el host Linux, coordinar el cambio con su responsable y añadir evidencia de compatibilidad de ambos consumidores antes de declararlo implementado.
