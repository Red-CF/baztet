# Roadmap baztet

El orden no es arbitrario: M3 mata la última dependencia del IDE, y solo
entonces el perfeccionamiento (M4) se basa en un uso honesto. M5 y M6
solo se ejecutan con evidencia, no por antojo.

## M3 — `baztet debug` · objetivo: quitar el IDE

Depuración desde terminal sin DAP externo ni IDE, construida siempre
sobre el motor del sistema (nunca uno propio): hoy lldb/gdb TTY,
mañana `lldb-dap` como motor de una TUI de debug propia.

**Rumbo definitivo** (desarrollo de largo recorrido, babysteps: cada
fase se pisa antes de nombrar la siguiente; ninguna está hecha hasta
que pasa en un monorepo real):

1. Lanzar el target bajo el motor (`baztet debug <target> [-- <args>]`:
   build con `-c dbg`, binario localizado vía BEP, TTY al debugger del
   sistema) — prototipado y retirado sin validar contra un monorepo real
   (dic. 2026): el subcomando sale del build y el debug volverá como
   pieza aparte cuando reanude el rumbo.
2. `lldb-dap` debajo, TUI mínima encima: lista de breakpoints visible
   en pantalla, `continue`/`halt`.
3. Fuente única de breakpoints: `.bazel/baztet-breakpoints.json`,
   versionable y compartible. El storage de editores (VSCode, JetBrains)
   no es portable: queda como origen de import, nunca como fuente de
   verdad. El IDE sigue siendo donde se navega código; baztet centraliza
   la gestión.
4. Paneles ricos: variables por frame, call stack navegable, colores.

**Done fase 1:** depurar un `cc_binary` real con breakpoints sin abrir
IntelliJ, en el monorepo propio. **Done fase 3:** los breakpoints
sobreviven a otro equipo.

Fuera de scope M3: JVM attach (Java/Scala) — tema aparte, el plugin
del IDE usa attach, no wrapper.

## M4 — Afinamiento por dogfooding · fricción sobre especulación

1. `docs/FRICTION.md`: una línea por molestia (fecha, comando, qué dolía)
   mientras baztet se usa para trabajar.
2. Cada 1-2 semanas: las 3 fricciones más repetidas se convierten en
   tickets; el resto se ignora.
3. Candidatos probables (predicción, se validan contra el log): resync
   tras editar BUILD, `test --json` para agentes, salir del TUI sin
   matar bazel.

## M5 — Rendimiento · solo con evidencia

1. Bench real del monorepo (`BAZTET_REAL_WS=... scripts/bench-real.sh`),
   tabla por fase.
2. Solo se toca lo que el bench acuse. Si acusa Bazel, baztet no puede
   ganar y M5 se cierra sin tocar código.
3. Único candidato gratis pre-bench: `console.text()` copia 256 KiB por
   frame del TUI; parseo incremental.

## M6 — UI · de uso real, no de antojo

1. Reset del gato en resize (walker se reconstruye en `pos=1` y salta
   al borde izquierdo).
2. El resto sale del friction log.

## Versiones

M3 = `feat/` + minor 1.4.0. M4/M6 = patches en el flujo normal.