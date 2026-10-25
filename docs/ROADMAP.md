# Roadmap baztet

El orden no es arbitrario: M3 mata la última dependencia del IDE, y solo
entonces el perfeccionamiento (M4) se basa en un uso honesto. M5 y M6
solo se ejecutan con evidencia, no por antojo.

## M3 — `baztet debug` · objetivo: quitar el IDE

Depuración desde terminal sin DAP ni cliente externo: el target se lanza
bajo un debugger real.

1. `baztet debug <target> [-- <args>]`: construye con `-c dbg`, localiza
   el binario en runfiles vía BEP y lanza el debugger TTY del sistema
   (`lldb` en macOS, `gdb` en Linux; `--lldb`/`--gdb` para forzar).
2. Banderas de build heredadas del project view, igual que `build`/`run`.
3. Fuera de scope M3: JVM attach (Java/Scala) — tema aparte, el plugin
   del IDE usa attach, no wrapper.

**Done:** depurar un `cc_binary` real con breakpoints sin abrir IntelliJ.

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