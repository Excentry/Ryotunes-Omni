# W26 — Baseline visual Ryotunes para Windows

Estado: baseline W26 validado por el usuario con los límites descritos en [comparación del 2026-11-26](#resultados-de-la-comparación-2026-11-26), [revalidación sin sesión del PR #122](#revalidación-y-comparación-w26-sin-sesión-del-pr-122-2026-12-02) y [validación de sesión y mini-player en Windows](#validación-en-windows-con-sesión-y-mini-player). Lyrics sigue la composición Linux; el usuario acepta el diseño Omni de Álbum, Artista, Search y Library. No se verificó la sesión autenticada en Linux ni el cotejo 1:1 del mini-player; esas omisiones no implican equivalencia y quedan aceptadas para este baseline.

## Autoridad visual

- El cliente Linux Quickshell/QML (`client/shell.qml`, `client/App.qml`, `client/Style.qml` y `client/chrome/`) es la referencia visual.
- `docs/DESIGN.md` define el lenguaje compartido: Ryoku-native, cálido, arquitectónico, denso sin agobio, artwork como foco, hairlines, radios compactos y movimiento con propósito.
- La UI Windows existente en `ui/` es el destino a comparar, no una autoridad que cambie la referencia.
- Windows puede adaptar integración de ventana e interacción que dependa del sistema; no debe cambiar composición, jerarquía ni carácter por conveniencia del framework.

## Rasgos que deben conservarse

1. **Marco de aplicación:** barra superior, rail de navegación, contenido, panel Queue/Lyrics y transporte persistente; separaciones y orden visual coherentes con `client/App.qml`.
2. **Artwork como centro:** portada dirige el foco; fondos/backdrop y acento acompañan, sin competir con el contenido.
3. **Sistema visual:** colores semánticos Ryoku cuando estén disponibles; oscuro casi tinta, claro cálido y contenido; acento derivado de artwork/proveedor según política.
4. **Tipografía:** los roles UI, display y mono de `client/Style.qml`; conservar sus jerarquías, escalas y etiquetas mono, sin sustituciones que cambien personalidad o densidad.
5. **Geometría:** cuadrícula de 4 px escalada, bordes finos, radios compactos y densidades de navegación/listas; evitar estética de tarjetas redondeadas genéricas.
6. **Reproductor:** barra inferior y Now Playing pertenecen al mismo sistema; transporte legible, controles centrados, artwork y estados consistentes.
7. **Movimiento:** transiciones como respuesta a navegación/acción; respetar reducción de movimiento y evitar animación ambiental añadida.

## Diferencias estáticas por validar visualmente

| Zona | Evidencia QML/Linux | Evidencia Svelte actual | Validación necesaria |
| --- | --- | --- | --- |
| Marco y medidas | `Style.qml`: titlebar 44 px, rail 248 px, panel 340 px, player 88 px y padding de página 32 px a escala 1. `App.qml` organiza rail, contenido, panel y transporte. | `layout.css` fija titlebar a 32 px; `+layout.svelte` calcula overlay para rail de 64/268 px y reserva 60 px para player. | Confirmar tamaño de ventana/DPI comparables y decidir si diferencias son intencionales o rompen silueta, alineación y espacio útil. |
| Colores y temas | `Style.qml` consume `Skin`/`Tokens` de Ryoku; acento puede seguir artwork, proveedor o skin. | `ryotunes.css` define paletas dark/light locales; `ryoku-live.ts` conecta tokens del host. | Verificar en runtime tema del sistema, paleta Ryoku, fallback y acento dinámico; no basta con que existan variables CSS. |
| Tipografía | QML selecciona `Skin.type.ui`, `display` y `mono`, además de fuente CJK. | `ryotunes.css` declara Space Grotesk, Fraunces y SpaceMono Nerd Font; las fuentes instaladas/cargadas se deben confirmar en Windows. | Comparar familia realmente renderizada, métricas, saltos/elipsis y títulos CJK con la misma escala. |
| Navegación | `Sidebar.qml`: grupos con micro-etiquetas mono, hairlines y filas de 40 px; rail nominal de 248 px. | `Sidebar.svelte`: grupos equivalentes y marca Ryotunes; anchura expandida 16.75 rem y rail compacto de 4 rem. | Comparar densidad, grupos, estados activos, marca y alineación; confirmar que colapsar no cambia identidad. |
| Home y páginas | `HomePage.qml` documenta saludo/hero, mood chips, pinned grid y shelves con paginación incremental. | `+page.svelte` usa `HomeHero`, `Shortcuts`, `RecentRail`, `Shelf`, favoritos y layout propio. | Comparar contenido equivalente, proporciones de hero/artwork, orden, márgenes y scroll con estados/datos iguales. |
| Transporte y Now Playing | `PlayerBar.qml`: tres zonas, transporte centrado en ventana, seek hairline; `NowPlaying.qml` es artwork-first con lyrics y wash. | `PlayerBar.svelte` y `NowPlaying.svelte` implementan equivalentes, pero conservan estilos y dimensiones propios. | Comparar altura, centrado real, portada, jerarquía, paneles, seek y estados playing/paused/vacío. |
| SvelteKit / WebView | No aplica a QML. | `ui/` es SvelteKit + adapter-static y Tauri API. El layout inicia estado, temas y bridge en cliente. | El framework puede servir la SPA local; validar CSS/fonts, rutas/fallback, almacenamiento, diálogos, APIs y Tauri IPC en WebView2. Build no equivale a compatibilidad runtime. |

Las diferencias de dimensiones son hallazgos de código, no defectos visuales confirmados. Resolverlas comparando capturas, no suponiendo que números idénticos siempre sean necesarios.

## Protocolo de comparación y cierre

Capturar Linux y Windows en resolución y escala equivalentes, con el mismo tema, proveedor, artwork, cuenta/datos y estado de reproducción. Cubrir como mínimo:

- Home con contenido cargado y ventana vacía/loading;
- Search con resultados;
- Library o playlist con filas/artwork;
- detalle de álbum/artista;
- Queue y Lyrics abiertos;
- Now Playing abierto;
- reproductor paused/playing y ausencia de pista;
- rail expandido/colapsado y tema dark/light.

Para cada par, registrar ventana y DPI, diferencias de composición/medidas, color, tipografía, recorte de artwork, scroll y estados; adjuntar capturas. Clasificar cada diferencia como `corregir para paridad`, `adaptación necesaria de Windows` (con motivo) o `pendiente de evidencia`. Cerrar W26 solo cuando las diferencias visuales no justificadas estén resueltas o aceptadas explícitamente y WebView2 haya sido comprobado aparte.

## Resultados de la comparación (2026-11-19)

Ambos lados desde `main` en `55efe72`, a 1376×820 y escala 1, sin cuenta y con los mismos datos públicos; entorno y comandos en el [changelog](CHANGELOG.md#w26--comparación-visual-en-ejecución-linuxwindows). Cada imagen muestra Linux a la izquierda y Windows a la derecha.

| Zona | Diferencia observada | Clasificación | Capturas |
| --- | --- | --- | --- |
| Tipografía | Windows renderizaba Times New Roman y Arial; Linux usa Fraunces, Space Grotesk y SpaceMono. | `corregir para paridad`, resuelto en PR #75 | [home](w26/dark-01-home-no-track.jpg) |
| Álbum | El botón Play aparecía sin texto en oscuro y casi ilegible en claro. | `corregir para paridad`, resuelto en PR #74 | [oscuro](w26/dark-04-album.jpg), [claro](w26/light-04-album.jpg) |
| Álbum | Windows usa cabecera a sangre con fondo de artwork y filas de dos líneas sin columnas; Linux usa portada a la izquierda y tabla con columnas Artist, Plays y Length. | `corregir para paridad` | [oscuro](w26/dark-04-album.jpg) |
| Artista | Windows usa banner a sangre y no tiene botón Play; Linux usa avatar circular, Play y tabla «Popular». | `corregir para paridad` | [oscuro](w26/dark-05-artist.jpg) |
| Search | Windows añade un panel «instrumento» en la cabecera y divide resultados y vista previa; Linux muestra secciones Songs y Albums en tabla. | `corregir para paridad` | [oscuro](w26/dark-02-search.jpg), [claro](w26/light-02-search.jpg) |
| Library | Windows añade panel «instrumento», contadores y pestañas propias; Linux usa pestañas Songs, Albums, Artists, Playlists, Local e Insights con tabla y subnavegación en el rail. | `corregir para paridad` | [oscuro](w26/dark-03-library.jpg) |
| Home | Mismo saludo, buscador y chips; Windows ordena los chips de otra forma, añade «Edit home» y muestra «Trending community playlists» donde Linux muestra «Picked for you». | `pendiente de evidencia`: el contenido es en vivo y debe compararse con los mismos datos | [oscuro](w26/dark-01-home-no-track.jpg), [claro](w26/light-01-home-no-track.jpg) |
| Barra de título | Windows mide unos 37 px y no tiene selector de proveedor, búsqueda global ni botones de panel; Linux mide 44 px y los tiene. | Proveedores: `adaptación necesaria de Windows` mientras sigan aplazados. Búsqueda y botones: `corregir para paridad` | [oscuro](w26/dark-02-search.jpg) |
| Rail | Windows muestra marcas kana a la derecha, rótulo «04PLAYLISTS列» sin separación y no tiene Downloads. | Rótulo: `corregir para paridad`, resuelto en PR #80. Kana: `pendiente de evidencia`; en Linux solo aparecen con decoración «rich», y con el Ryoku actual (sin `Tokens.decor`) el cliente resuelve «calm», aunque su skin de respaldo es «rich». Windows no tiene ese ajuste; se decidió conservarlas hasta la personalización de la fase 6. Downloads: pendiente de la fase 3 | [oscuro](w26/dark-01-home-no-track.jpg) |
| Rail colapsado | Windows deja un rail de iconos de unos 56 px; Linux lo oculta del todo. | `corregir para paridad`: decidido el 2026-11-20 ocultarlo del todo como Linux; PR #79 | [oscuro](w26/dark-06-rail-collapsed.jpg) |
| Tema claro | La paleta clara heredada de upstream (v2.3) tiñe el rail de salvia y la barra de título y la del reproductor de gris azulado; en Linux las tres usan el mismo papel cálido que el contenido. | `corregir para paridad`: decidido el 2026-11-20 igualar las tres zonas a Linux; PR #81. El papel del contenido aún difiere un poco y los tintes de tarjetas y chips se mantienen | [claro](w26/light-01-home-no-track.jpg) |
| Cola | Q en Windows abre Now Playing con pestañas (`tabbedPlayer`); Linux abre el panel lateral Queue/Lyrics junto al contenido. | `corregir para paridad`: decidido el 2026-11-20 que Q y el botón de cola abran el panel lateral; Now Playing queda en Ctrl+E; PR #78 | [cola](w26/dark-09-panel-queue.jpg) |
| Now Playing | Windows muestra artwork en un panel «Live preview» y la cola o letras en una columna; Linux muestra artwork, título grande y letras sobre fondo difuminado. | `corregir para paridad` | [letras](w26/dark-11-nowplaying-lyrics.jpg) |
| Reproductor | Misma estructura de tres zonas y transporte centrado; Windows añade un indicador a la izquierda, botones + y ⋯, y la línea de seek tiene otra forma. | `corregir para paridad`, menor | [reproduciendo](w26/dark-07-playing.jpg) |
| Carga inicial | A 1,5 s Linux muestra esqueletos y Windows ya tenía contenido de la caché de página. | `pendiente de evidencia` | [oscuro](w26/dark-00-home-loading.jpg) |

La captura de Linux para «Now Playing con cola» muestra el panel lateral vacío en vez de la vista Now Playing; hay que repetirla antes de comparar ese estado.

## Resultados de la comparación (2026-11-26)

Comparación repetida en `e25c2c1` con el laboratorio de `scripts/dev/visual-parity/`: 20 estados pareados a 1376×820, escala 1, sin cuenta y con datos públicos. Las capturas lado a lado están en [`w26/2026-11-26/`](w26/2026-11-26/). Linux se ejecutó en el contenedor Arch del laboratorio (Rust 1.100.0, Quickshell 0.3.2); Windows compiló la UI Svelte/Tauri y capturó WebView2. La compilación Linux terminó tras un timeout inicial de 120 s al continuar incrementalmente; el segundo intento terminó correctamente en 1m15s. Cargo reportó la advertencia existente de dependencia `vergen` no usada.

La comparación confirma que continúan estas diferencias clasificadas para corregir:

| Zona | Diferencia observada | Estado |
| --- | --- | --- |
| Álbum | Windows conserva cabecera a sangre con texto descriptivo y filas de dos líneas; Linux usa portada a la izquierda, metadatos compactos y tabla con columnas. | Aceptada como diseño Omni por el usuario |
| Artista | Windows conserva banner y lista “Top songs”; Linux usa avatar circular, botón Play y tabla “Popular”. | Aceptada como diseño Omni por el usuario |
| Search | Windows conserva cabecera “instrumento”, lista con preview seleccionado y no presenta las secciones Songs/Albums como tablas Linux. | Aceptada como diseño Omni por el usuario |
| Library | Windows conserva cabecera de instrumento, contadores, tabs propias y panel vacío; Linux usa tabs y tabla en el área principal. | Aceptada como diseño Omni por el usuario |
| Now Playing | Windows presenta artwork en panel separado y letras en columna; Linux integra portada y metadatos a la izquierda, con letras sobre el fondo del artwork. | Corregida en el follow-up del 2026-11-26; [captura Windows 11](w26/2026-11-26/dark-11-nowplaying-lyrics-windows11.png) |
| Home | Orden de chips y shelves/contenido difieren; recomendaciones son datos vivos y no equivalen entre capturas. | Pendiente de comparación con datos controlados |

El rail colapsado, botones del álbum, fuente embebida, color claro y estados de reproducción se volvieron a capturar. El follow-up del 2026-11-26 adapta Lyrics a la composición Linux y la verifica en Windows 11; las diferencias de Álbum, Artista, Search y Library siguen aceptadas por el usuario como diseño Omni. No se hizo comparación autenticada. Los recortes de Home y conteos no son directamente comparables porque el contenido es vivo.

Entorno de la comparación inicial reportado por el host: `Windows 10 Pro`, versión `10.0.26300.0`, Node `v26.13.0`, pnpm `12.18.0`, Cargo `1.99.1`. El follow-up posterior confirmó `Windows 11 Pro`, build `26300`, y renderizó Lyrics en WebView2.

Esta comparación no cubrió sesión iniciada, ventana mini, otras resoluciones/escalas ni proveedores distintos de YouTube Music.

## Validación en Windows con sesión y mini-player

| Zona | Resultado en Windows | Límite aceptado |
| --- | --- | --- |
| Sesión iniciada | Home mostró secciones con artwork y Biblioteca mostró sus pestañas sin aviso de error. | Linux no se probó con sesión autenticada; no se afirma paridad autenticada. |
| Mini-player | Portada a la izquierda; título, pestañas, seek y transporte a la derecha, como dispone `client/mini/MiniPlayer.qml`. Los títulos largos usaron elipsis. Queue conservó el scroll, Lyrics mantuvo visible la línea activa y Play/Pause cambió de icono. | Windows se validó en ejecución y contra QML; no se obtuvo referencia Linux 1:1. |

La apertura y el retorno del mini-player se repitieron sin reproducir el fallo previo. Las capturas Windows a 724×356 y escala 1 se conservaron durante la revisión; luego se retiraron los artefactos temporales como se había acordado. No se obtuvo una referencia Linux 1:1. El [changelog](CHANGELOG.md#w26--comparación-visual-en-ejecución-linuxwindows) registra el entorno, el cierre aceptado y los límites de la prueba.

## Revalidación y comparación W26 sin sesión del PR #122 (2026-12-02)

En Docker Desktop `linux/amd64`, el laboratorio Arch de `scripts/dev/visual-parity/` compiló `ryotunesd` desde `394bf39` con `cargo build --locked -p ryotunesd`. El test `cargo test --locked -p ryotunes-core late_radio_hydration_does_not_repeat_autoplay_tracks` pasó (1/1). `capture.sh` generó 20 capturas públicas en claro/oscuro; `playback.json` confirmó *Get Lucky* de Daft Punk avanzando a 45,2 s.

Windows se compiló con `pnpm build` y `cargo tauri build --debug --no-bundle -- --locked`. Para conservar un perfil visual preexistente de 428 archivos, la captura WebView2 usó un identificador aislado nuevo. Ambos lados usaron viewport 1376×820 y escala 1; el comparador produjo 20 JPEG pareados en [`w26/2026-12-02/`](w26/2026-12-02/). Fraunces y Space Grotesk cargaron como fuentes propias en WebView2. El estado de rail colapsado quedó correctamente capturado en ambos lados. Home y Search difieren por datos en vivo; se mantienen las diferencias de composición ya aceptadas en Search, Library, Álbum y Artista. Home cargando mostró skeletons en Linux y contenido cargado en Windows al segundo 1,5. Now Playing/Lyrics conserva la composición de dos columnas.

No se comparan `dark-10-nowplaying-queue` ni `light-10-nowplaying-queue`: la captura Linux muestra Queue vacío y no representa el mismo estado que Windows. Las capturas son sin sesión y no incluyen mini-player Linux. El intento de capturarlo falló en Weston headless, que no ofrece el protocolo layer-shell requerido; la adaptación temporal a una ventana flotante tampoco generó una captura válida. El capturador aplicó `set_volume(0)` antes de playback y la llamada terminó sin error; el volumen cero es mute en el reproductor. El `volume: 100` de `playback.json` es la preferencia guardada, no el nivel activo. Estas limitaciones quedan aceptadas para el baseline W26; no se afirma paridad en los estados excluidos.

## Alcance y límites

- W26 no autoriza mejoras de navegación, accesibilidad, nuevas funciones, cambio de marca ni rediseño; esas propuestas requieren trabajo separado.
- La tabla de diferencias estáticas se basa en el código fuente; la comparación en ejecución de 2026-11-19 cubre solo los estados sin sesión listados arriba.
- `pnpm check`/`pnpm build` comprueban frontend, no fidelidad visual ni WebView2. W26 no establece paridad para sesión autenticada Linux, mini-player Linux, otras resoluciones/escalas ni proveedores distintos de YouTube Music.
