# W64 — ADR: editor libre de layout en Windows

**Estado:** revisión completada; editor libre aplazado.

**Decisión recomendada:** aplazar el editor libre y mantener los presets como alcance de la fase 6. Cualquier implementación requiere aprobación explícita.

## Contexto

W62 define dos densidades y cuatro presets que combinan densidad con el modo de paneles o pestañas del reproductor. La densidad se puede ajustar por separado. El [registro de W62](CHANGELOG.md#2026-12-03--w62-densidad-y-presets-ui) documenta persistencia, teclado y revisión en la ventana mínima de 900 × 620. Al 200 % se revisó el espacio disponible, pero la pantalla no permitió probar ese mínimo.

La [ventana principal](../../ui/src/routes/+layout.svelte) coordina la navegación lateral, el contenido, Now Playing, Queue, Lyrics y la barra de reproducción. Mover paneles afecta al espacio disponible y al recorrido de foco. La [propuesta W63](https://github.com/Excentry/Ryotunes-Omni/pull/123) separa las preferencias de interfaz de los tokens de skin, el zoom del WebView y el estado de producto. Si se añade composición persistente, debe tratarse como una preferencia de interfaz. El alcance de este ADR es la ventana principal en Windows.

## Casos de uso

| Necesidad | Cobertura actual | Qué quedaría por resolver |
| --- | --- | --- |
| Ver más pistas en una ventana pequeña. | Densidad compacta y navegación colapsable. | Si sigue faltando espacio, identificar qué control o contenido queda fuera antes de proponer un nuevo arreglo. |
| Concentrarse en la pista actual y alternar entre cola y letras. | Listening focus y Compact focus permiten usar pestañas en Now Playing. | Comprobar si algún flujo necesita mostrar cola y letras a la vez con una disposición que los paneles actuales no permiten. |
| Mantener la cola visible junto a la biblioteca sin quitar espacio al contenido principal. | La cola se puede abrir como panel; su posición se define en la ventana principal. | Un cambio acotado de posición podría servir si se observa un problema repetido al navegar y editar la cola. |

Son hipótesis de uso. La comparación visual de [W26](W26-VISUAL-BASELINE.md) describe diferencias de composición, pero no establece demanda de edición libre.

## Alternativas

| Alternativa | Beneficio y costo |
| --- | --- |
| Mantener densidad y presets. | Cubre espacio y foco con composiciones conocidas. Los paneles conservan las posiciones definidas por la app. |
| Añadir una opción acotada para un panel. | Permite resolver un caso concreto con un conjunto finito de variantes. Si una variante resulta útil, se puede ofrecer como ajuste o preset. |
| Permitir mover y redimensionar paneles libremente. | Da más control, pero obliga a definir reglas de tamaño, colisión y reflujo, un modelo persistente y recuperación cuando cambia el espacio disponible. Cada cambio de navegación o reproductor debe seguir funcionando con layouts guardados. |

## Requisitos para reconsiderar un editor

- Cada operación disponible con arrastre debe tener un control equivalente de teclado y un control de puntero que funcione con clics sin arrastrar. Debe poder cancelarse la edición con Escape, con foco de vuelta al control de entrada.
- El orden de tabulación y de lectura debe seguir una secuencia coherente con la composición. El foco debe ser visible y conservarse al mover un panel; el lector de pantalla debe anunciar el panel, su nueva posición y los resultados de guardar o restaurar.
- Settings, navegación y controles de reproducción deben seguir accesibles al reducir, redimensionar o escalar la ventana. Si la composición no cabe, la app debe mostrar un arreglo usable y permitir restaurar el predeterminado sin borrar la skin, preferencias ajenas, cola ni sesión.
- La restauración debe tolerar datos inválidos, paneles retirados y versiones desconocidas. Un layout incompatible no debe impedir el arranque ni sobrescribirse automáticamente.

## Costo de pruebas

Estimación de cobertura, sin estimar horas: con dos temas, dos densidades, tres anchos (mínimo, intermedio y amplio) y dos estados de reproducción (sin pista y con pista), una revisión exhaustiva parte de **24 combinaciones por composición fija**. Es una referencia del crecimiento de la matriz, no una exigencia de capturar todos los cruces. Un editor libre añade geometrías continuas y transiciones entre ventana grande y pequeña; habría que automatizar invariantes y seleccionar manualmente los bordes de mayor riesgo.

| Nivel | Cobertura adicional si se aprueba |
| --- | --- |
| Pruebas unitarias | Restricciones de posición y tamaño, migración, guardado inválido, IDs retirados y restauración. |
| Pruebas de interfaz | Mover, cancelar, guardar y restaurar; foco y orden de lectura; transiciones de paneles y pestañas con y sin pista; reinicio y cambio de tamaño con un layout guardado. |
| Windows con WebView2 | Recorrido con teclado, puntero y Narrador; ventana mínima y ventana amplia, DPI 100/125/150/175/200 % y zoom del WebView. Para verificar el mínimo al 200 %, hace falta una pantalla que permita alcanzarlo. |

## Criterio de reapertura

Mantener el aplazamiento mientras no exista un flujo repetible de escucha o navegación que un preset, la densidad o una sola opción de panel no puedan resolver. Para reconsiderar el editor tras aceptar este ADR, documentar el caso con pasos y tamaños de ventana, explicar por qué una opción acotada no basta y acordar responsable y cobertura para las pruebas de accesibilidad y recuperación. Si una opción acotada cubre el caso, evaluarla por separado. Implementar el editor sigue sujeto a aprobación.

## Resultado de la revisión

Se acepta el aplazamiento para esta fase: la evidencia disponible no identifica un flujo repetible que los presets, la densidad o los paneles actuales no cubran. No se implementa el editor. La revisión no aprueba una futura implementación; el criterio de reapertura sigue vigente.
