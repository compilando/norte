+++
id = "history"
title = "Historia de navegación"
tags = ["basics"]
see_also = ["panes", "tabs"]
commands = [
    "nav.back",
    "nav.forward",
    "pane.history",
    "pane.history-left",
    "pane.history-right",
    "dialog.confirm",
    "dialog.confirm-other",
    "dialog.remove",
    "dialog.clear",
    "dialog.add",
    "dialog.filter",
    "pane.popular",
    "nav.set-jump-point",
    "nav.jump-back",
    "pane.hotlist",
    "pane.edit-path",
    "app.goto",
    "app.orders",
    "layout.assistant",
]
+++

# Historia de navegación

Cada panel recuerda por dónde ha pasado, y lo recuerda de tres formas
porque son tres preguntas distintas: de dónde vengo, por dónde he estado y a
dónde voy siempre.

## Atrás y adelante

{{cmd:nav.back}} devuelve el panel al directorio del que venía, y
{{cmd:nav.forward}} deshace ese paso. Cada panel recorre su propio rastro, y
ninguna de las dos teclas mueve el foco.

Es un RASTRO, no una lista. De un directorio a un segundo y de ahí a un
tercero, dos veces atrás llega al primero. Una lista de los últimos visitados,
recorrida como si fuera un rastro, oscilaría entre los dos más recientes para
siempre; por eso «dónde estaba hace un momento» y «por dónde ha pasado este
panel» son dos preguntas distintas: la segunda es el popup de
{{cmd:pane.history}}, y volver atrás nunca le añade nada.

Navegar a un sitio nuevo desde la mitad del rastro olvida la rama de la que te
saliste, igual que en un navegador. Ofrecer un «adelante» hacia una historia
que ya has abandonado es el fallo que todo el mundo conoce.

Un paso que no llega se rebobina: no te fuiste, así que el rastro se queda como
estaba. Vale tanto para el paso que **falla** como para el que **abandonas**
con Esc mientras lista: en los dos casos el panel sigue enseñando lo mismo, y
un rastro que diera el paso por bueno te mandaría «adelante» al directorio que
ya está en pantalla. Cuando el motivo es que el directorio **ya no está**,
además sale del rastro, de la rama de delante y del popup de historial, de modo
que la tecla no puede dejarte atrapado en un directorio que se ha demostrado
que no existe. Cualquier otro fallo lo conserva: un host caído o un directorio
que no puedes leer siguen siendo sitios, y pueden responder al siguiente
intento.

El paso que se para a preguntar por la clave desconocida de un host es el único
que ESPERA: ni se da ni se deshace hasta que respondes, porque confiar en la
clave reanuda esa misma navegación. Si confías, el paso se termina; si deniegas,
o si el paso reanudado falla, se rebobina como cualquier otro que no llegó.

> 💡 Cuando ya no queda rastro hacia atrás, la tecla lo dice. Una tecla que se calla es indistinguible de una rota.

## La lista

{{cmd:pane.history}} abre la lista de los sitios por los que ha pasado el
panel, del más reciente al más viejo. La primera fila es donde estás ahora,
marcada «aquí», y el cursor empieza en la siguiente. Las que todavía puedes
recuperar con {{cmd:nav.forward}} llevan «adelante».

{{cmd:pane.history-left}} y {{cmd:pane.history-right}} abren la de un lado
concreto de la pantalla: lo que elijas navega ese panel aunque el foco esté
en el otro.

Dentro de la lista:

- {{cmd:dialog.confirm}} va al directorio;
- {{cmd:dialog.confirm-other}} lo abre en el OTRO panel, sin mover el foco;
- {{cmd:dialog.remove}} lo quita de la lista y del rastro;
- {{cmd:dialog.clear}} vacía la historia de ese panel;
- {{cmd:dialog.add}} guarda la fila como favorito, con el nombre ya propuesto;
- {{cmd:dialog.filter}} filtra la lista mientras tecleas, y `Esc` quita el
  filtro.

## Populares

{{cmd:pane.popular}} lista los directorios a los que más vas, ordenados por
visitas. Es UNA lista para toda la sesión, no una por panel: la pregunta es a
dónde sueles ir, y no cambia según el lado desde el que la hagas. Las mismas
teclas de la lista valen aquí.

## Punto de salto

{{cmd:nav.set-jump-point}} marca el directorio actual del panel y
{{cmd:nav.jump-back}} vuelve a él desde donde estés. Volver es una
navegación normal, así que {{cmd:nav.back}} te devuelve a donde estabas antes
del salto.

## Qué se guarda

La historia, el punto de salto y los populares viven en la sesión: siguen ahí
al volver a abrir norte. Cuántos directorios recuerda cada panel lo decide
`[ui] history_size`, entre 5 y 64; si no dices nada, 30.

Los favoritos ({{cmd:pane.hotlist}}) son otra cosa: los eliges tú y viven en
tu configuración.

> 💡 Un directorio al que vuelves a menudo merece un favorito: el panel recuerda por dónde ha pasado, y los favoritos son comunes a los dos paneles.

En la ventana, los botones laterales del ratón son atrás y adelante. Un
terminal no recibe esos botones.

# Editar la ruta del panel

{{cmd:pane.edit-path}} convierte la ruta del panel en una línea editable,
con la ruta entera seleccionada, como la barra de dirección de Krusader o
de un navegador. Escribir la sustituye; una flecha, Inicio o Fin la
conservan para cambiar un trozo. Intro va allí, Esc la deja como estaba y
Tab completa el nombre de una carpeta. Para copiarla, Ctrl+C en la ventana
y Ctrl+Insert en el terminal, donde Ctrl+C cierra norte.

Una carpeta local se edita como la escribirías. Una remota, o una con un
nombre que no es texto, se edita con su esquema (`sftp://…`, `%E9` en lugar
de un byte), así que Intro sin tocar nada te deja donde estabas. Tab solo
completa nombres de la carpeta que el panel tiene en pantalla, que es la
única cuya lista está a mano.

En `krusader`, `cua` y `vim` está en `ctrl+l`; en `orthodox`, en `alt+L`.
Los otros tres importados no la atan —ninguno trae esa tecla—: menú Ir.

# Ir a cualquier sitio

{{cmd:app.goto}} abre una sola caja de búsqueda. Vacía, lista todo lo que
puede ser un destino, en secciones: la ruta que estás tecleando, la historia
de este panel, los sitios a los que más vuelves, tus favoritos, tus
conexiones y —si tienes índice semántico— lo que el índice encuentre.
Escribe y suben las mejores coincidencias, con las letras que casaron
resaltadas; las flechas se mueven fila a fila, saltándose los títulos, e
Intro te lleva.

El primer carácter cambia lo que lista la caja. `>` lista las órdenes —es lo
que abre {{cmd:app.palette}}— con su categoría, su tecla y, atenuadas y con
el motivo, las que aquí no se pueden ejecutar; si no hay nada tras el `>`,
salen primero las últimas que ejecutaste. `?` lista las páginas de ayuda.
Borra el prefijo y vuelves a los sitios, sin cerrar. `F1` sobre una orden
abre su página.

No sustituye a ninguna de las listas de arriba: cada una sigue teniendo su
tecla y su pantalla, donde se ven enteras y se pueden borrar entradas. Ésta
es la que sirve cuando no te acuerdas de en cuál de las cinco estaba lo que
buscas.

Tres cosas que conviene saber. Una ruta cuenta como ruta si empieza por `/`,
por `~` o si lleva esquema (`sftp://…`); `~` es tu carpeta personal, no la
del panel. Una relativa no cuenta a propósito: «a dónde voy» no puede
depender de dónde estabas. Y el índice semántico se pregunta a partir de
tres letras, contesta cuando puede —no es instantáneo— y su sección aparece
abajo sin mover lo que estuvieras mirando; si no lo tienes encendido,
simplemente no sale.

En los presets `orthodox`, `cua` y `vim` está en `ctrl+g`. Los cuatro
importados no lo atan, porque ninguno de los gestores que transcriben tiene
una tecla equivalente: en ésos se llega por el menú Ir, donde está el
primero. En esos cuatro, {{cmd:app.palette}} abre la caja con `>`; bórralo
para buscar sitios.

## Órdenes: `:`

{{cmd:app.orders}} abre la misma caja con `:` escrito, y la línea pasa a ser
una orden: `sel ext:pdf age<30d | cp >other`. Mientras escribes se marcan las
filas que casa el `sel`; Esc devuelve las marcas que tenías. Intro ejecuta la
última etapa por el mismo diálogo que abre su tecla: una copia sigue
preguntando.

La caja sugiere lo que puede venir después: verbos, claves, las extensiones
y los nombres del panel (primero los marcados), `>other`, `>here` y las
carpetas a las que vas a menudo. Tab toma la primera sugerencia, o la que
eligió una flecha o un clic. Mientras la línea ya tiene sentido, Intro la
ejecuta y nunca toma una sugerencia; mientras no lo tiene, Intro toma la
primera solo si es un verbo o una clave, nunca un destino ni un nombre.

- `sel` lleva términos que deben cumplirse todos: `ext:pdf,jpg`,
  `name:*borrador*` o un glob suelto, `name=NOMBRE` para un nombre exacto
  (`name=*` es el fichero que se llama `*`), `size>10M`, `age<7d`
  (`s m h d w`; `m` son minutos), `type:file|dir|link`, y `!` delante niega
  uno. Las filas que el listado aún no ha medido se miden antes; Esc lo
  detiene.
- Después, una acción: `cp >other`, `mv >here`, `cp >/una/ruta`, `trash`,
  `mkdir NOMBRE`, `cd RUTA`, o cualquier comando por su nombre (`pane.swap`).
- `log` abre la línea de tiempo; `undo 3` deshace tus tres últimas
  operaciones, tras preguntar.

Un nombre que no es texto, o que lleva un espacio o `|`, se escribe con
escapes: `\xff`, `\ `, `\|`; cualquier espacio, también uno de no ruptura,
separa palabras. Un nombre que escribes encuentra la entrada que nombra
aunque esté guardada descompuesta, o en la codificación con la que el panel
lee los nombres. Un `sel` que no casa nada no ejecuta nada: nunca cae en la
fila bajo el cursor.

## El asistente: `@`

{{cmd:layout.assistant}} abre un panel donde describes la tarea en palabras;
trabaja sobre los paneles abiertos. Escribir `@` en la
caja hace lo mismo con lo que sigue. Cada respuesta es o bien una orden de la
gramática de arriba, que revisas y aplicas con Intro sobre la línea vacía
(abre el mismo diálogo que su tecla), o bien una respuesta. Esc mientras
piensa cancela la pregunta; otro Esc devuelve las teclas.

Con el panel abierto, {{cmd:pane.switch}} también llega a él: los listados y
luego el asistente. Dentro, Tab completa un `@` o un `/` a medio escribir y,
si no hay nada que completar, pasa al siguiente panel; Shift+Tab vuelve al
listado. Su propia tecla le da las teclas si las tiene otro panel, y lo
cierra si ya las tenía.

Para lo que cambia el sistema y no tus ficheros — reiniciar un servicio,
matar un proceso, instalar un paquete — responde con un **comando**: una
línea, la shell para la que es y por qué. Intro sobre la línea vacía lo abre
en una pestaña nueva del panel de terminal, escrito y SIN ejecutar. El teclado
se queda en el asistente, así que un segundo Intro no ejecuta nada: ve a la
pestaña, lee la línea y pulsa Intro allí tú, o cierra la pestaña. Para
copiarlo en vez de eso: el botón Copiar en la ventana, `ctrl+y` en el
terminal. Un carácter fuera de ASCII sale marcado, porque una `і` cirílica
parece una `i` latina en una dirección web. Una shell sin editor de línea
moderno (`dash`, `cmd`)
recibe una pestaña vacía, y también una cuyo arranque abre un programa a
pantalla completa como tmux; copia la línea entonces.

Está apagado hasta que lo enciendes en `norte.toml` (`[ai] enabled = true` y
un proveedor). No cambia nada sin preguntarte antes. Para responder lee
nombres, tamaños, fechas y tus operaciones recientes, y solo bajo las carpetas
de tus dos paneles, menos las rutas que vetes en `[ai]`. Lo que un fichero
DICE solo lo lee si aceptas, y un comando solo lo ejecuta si aceptas, como se
explica abajo.

### Pasos y habilidades

Para responder, el asistente mira: lista una carpeta, suma tamaños, busca por
nombre. Mientras trabaja, cada paso aparece bajo tu pregunta («find /d …
212»). Al terminar se pliegan en una línea, «3 pasos · 1.2 s»: Espacio con la
línea vacía (o un clic en la ventana) los despliega. Si un paso encontró
ficheros, la respuesta ofrece **Ver los N**: Intro con la línea vacía abre una
pestaña de resultados con esa misma búsqueda, para que compruebes la
respuesta contra los ficheros. Tras 12 pasos se detiene y dice que no
terminó.

Una **habilidad** es una receta escrita para una pregunta que se repite.
Teclea `/` con la línea vacía para verlas, Tab para completar un nombre, y
luego `/largest`, `/count pdf` o `/find facturas` e Intro. Sin `/`, el
asistente puede seguir una habilidad por su cuenta.

### Leer ficheros

`/read` lee ficheros y responde sobre ellos («¿qué preaviso pide este
contrato?»); `/summarise` los resume. Lee PDF, Word (DOCX), OpenDocument
(ODT) y texto plano, Markdown y CSV; también imágenes, si el modelo las ve. Un
PDF escaneado sin texto se dice que no lo tiene, nunca se adivina.

Antes de que nada salga de tu máquina hacia un modelo remoto, el asistente
PREGUNTA: una tarjeta dice a qué proveedor, desde qué carpeta, cuántos
ficheros y cuánto ocupan, y los primeros nombres. Responde con **1** (una
vez), **2** (siempre) o **3** (no) — Esc es no — o con los botones en la
ventana. Intro no responde, y una tecla pulsada justo cuando aparece la
tarjeta se descarta: nada tecleado de antemano dice que sí. No, no envía
nada. «Siempre» vale para esa habilidad, ese proveedor y esa carpeta y lo
que cuelga de ella; edita la habilidad, cambia de proveedor o lee una
carpeta más amplia y vuelve a preguntar. Solo se ofrece cuando nombras la
habilidad con `/`: una que el asistente eligió por su cuenta pregunta
siempre. Un modelo en tu propia máquina nunca pregunta.
Pasados 20 ficheros o 20 MB en una pregunta, vuelve a preguntar si sigue.

Bajo la respuesta, una línea dice qué salió: «↗ contenido enviado a work: 3
ficheros · 1.2 MB (dijiste que sí)». Ajustes → IA lista cada «siempre» que
diste; Intro (o el botón) lo retira.

### Ejecutar comandos

Mientras mira, el asistente puede pedir EJECUTAR un comando — `img2pdf *.png
-o todo.pdf` en la carpeta del panel activo. Una tarjeta muestra la línea
entera, la carpeta, si corre en un sandbox, que su salida va al proveedor, y
por qué. Responde **1** (una vez), **2** (siempre ese programa en esta carpeta
y lo que cuelga de ella) o **3** (no). Tras el 3 puedes escribir por qué —
«usa pdfunite» — e Intro lo envía con el no, para que el asistente pruebe de
otra forma; Esc es un no a secas. Intro en la tarjeta no responde nada.

Listar y medir dentro de tus paneles (`ls`, `du`, `df`, `stat`…) corre sin
preguntar, como el mirar del propio asistente. Una línea que borra,
sobrescribe, redirige a un fichero, mata procesos, usa `sudo`, cambia de
carpeta (`cd`) o deja algo corriendo (`&`), o una que norte no sabe leer
entera, pregunta siempre y nunca ofrece «siempre»; igual
una que imprime lo que dicen los ficheros (`cat`, `grep`, un script), porque
eso es contenido que sale. Ajustes → IA lista los «siempre» que diste, junto a
los de ficheros; `[ai] commands = "off"` apaga la ejecución del todo.

Mientras corre, sus últimas líneas aparecen bajo los pasos. Esc (o Parar el
comando en la ventana) para el COMANDO; el asistente sigue y se entera. Se
para de todas formas a los 10 minutos, y de su salida se guardan los primeros
y los últimos 15 000 bytes. Cada comando ejecutado queda en el journal, con su
línea y su carpeta; no se puede deshacer.

En Linux con `bwrap` instalado, el comando ve tus ficheros en solo lectura
salvo la carpeta del panel y un `/tmp` privado; las carpetas que vetas y los
ajustes de norte quedan ocultos. Sin `bwrap`, y en Windows y macOS, la tarjeta
dice «sin aislar». Un comando que te necesita al teclado (`sudo`, `ssh host`,
un editor) no se ejecuta: se abre una pestaña de terminal con él escrito, para
que pulses Intro tú.

Las tuyas son ficheros Markdown en `<config>/skills/*.md`; una con el nombre
de una incorporada la sustituye. El fichero empieza con TOML entre líneas
`+++`:

```
+++
name = "largest"          # lo que tecleas tras /: a-z, 0-9 y -
title = "What takes the most space"
description = "Finds the biggest folders and files here."
family = "basic"
tools = ["list", "sizes", "find", "stat"]   # también "log", "read"
content = "none"          # "send" para usar "read": siempre pregunta antes
+++
```

seguido de las instrucciones, en palabras normales. Un fichero que norte no
puede usar sigue en la lista, marcado como roto, con el motivo.

### Tablas

`/classify` reparte ficheros en las clases que nombres («facturas, recibos,
otros»); `/extract-fields` saca de cada uno los valores que nombres (una
fecha, un total, quién lo envía). Cada fichero va al modelo POR SEPARADO,
tras la misma tarjeta que leer, así que un fichero nunca puede influir en lo
que se dice de otro. La respuesta es una tabla: su línea dice cuántas filas
y cuántas fallaron, y con `/classify` cuántas de cada clase — contadas por
norte a partir de las filas, nunca por el modelo. Espacio sobre esa línea
(un clic en la ventana) la despliega. Un fichero que no se pudo leer, no
tenía texto o no obtuvo una respuesta válida es una fila que dice por qué.

`/export` escribe la última tabla en un fichero NUEVO en la carpeta en la
que estás: CSV, Excel (`xlsx`) o Markdown. Nunca escribe encima de un
fichero: si `facturas.csv` existe, escribe `facturas (2).csv`. El fichero
queda en el journal, como cualquier fichero que crea norte. Una celda que una hoja de
cálculo ejecutaría como fórmula (empieza por `=`, `+`, `-`, `@`) se escribe
con un `'` delante en CSV.
