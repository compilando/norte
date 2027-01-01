+++
id = "panes"
title = "Dos paneles, un destino"
tags = ["basics"]
see_also = ["selection", "copying", "history", "compare", "sync", "profiles"]
commands = [
    "pane.switch",
    "cursor.up",
    "cursor.down",
    "cursor.page-up",
    "cursor.page-down",
    "cursor.top",
    "cursor.bottom",
    "nav.enter",
    "nav.parent",
    "pane.refresh",
    "pane.mirror",
    "pane.mirror-target",
    "pane.send-left",
    "pane.send-right",
    "pane.sync-nav",
    "pane.pull",
    "pane.swap",
    "pane.select-drive",
    "pane.select-drive-left",
    "pane.select-drive-right",
    "layout.split-h",
    "layout.split-v",
    "layout.focus-next",
    "layout.focus-prev",
    "layout.close-slot",
    "layout.grow",
    "layout.shrink",
    "layout.equalize",
    "layout.flip",
    "layout.set-target",
    "layout.places",
    "layout.preview",
    "layout.processes",
    "layout.metadata",
    "layout.log",
    "layout.disk-map",
    "layout.timeline",
    "app.undo",
    "layout.terminal",
    "terminal.new",
    "terminal.new-profile",
    "terminal.next",
    "terminal.prev",
    "terminal.rename",
    "terminal.decorate",
    "terminal.close",
    "layout.pick",

    "pane.tree",]
context = ["browse"]
+++
En pantalla hay siempre dos paneles. Uno tiene el foco: es donde se mueve el
cursor y de donde lee cualquier comando. El otro es el destino.

{{cmd:pane.switch}} le pasa el foco al otro panel. Lo demás sale de quién lo
tenga: {{cmd:nav.enter}} entra en la entrada bajo el cursor y
{{cmd:nav.parent}} sube al padre, dejando el cursor sobre el directorio del
que acabas de salir.

{{cmd:pane.refresh}} relee el listado, y relee **los dos** paneles, no solo el
que tiene el foco: un cambio hecho fuera de norte rara vez respeta cuál
estabas mirando. Los directorios locales se vigilan y se refrescan solos; un
remoto o un archivo comprimido no, así que esa es la tecla que te dice la
verdad sobre ellos.

Ningún comando pregunta *hacia dónde*. Por eso a un gestor ortodoxo le bastan
tan pocas teclas, y por eso el segundo panel no es una preferencia de
disposición con la que se pueda discutir.

# Mover el cursor

{{cmd:cursor.up}} y {{cmd:cursor.down}} avanzan una fila,
{{cmd:cursor.page-up}} y {{cmd:cursor.page-down}} una pantalla, y
{{cmd:cursor.top}} y {{cmd:cursor.bottom}} van a los extremos del listado.

El cursor es del panel, no de la pantalla: cada uno lleva el suyo, y un panel
al que vuelves está donde lo dejaste, en la fila en la que lo dejaste. Eso es
también lo que hace utilizable el segundo panel como destino mientras trabajas
en el primero.

El cursor es a lo que recurre un comando cuando no hay nada marcado: una fila
es un lote de uno, y no necesita tecla propia. De eso va [[selection]].

# El destino es un panel, no un disco

El panel inactivo puede ser un host SFTP, un bucket de S3 o el interior de un
archivo comprimido. Copiar no cambia de comportamiento por eso; de ello va
[[copying]].

Cada panel guarda su propio historial de directorios y su propio orden, así
que el lado remoto puede no parecerse en nada al local sin que ninguno de los
dos tenga que ceder.

# Mandar una ubicación al otro lado

{{cmd:pane.mirror}} manda el **otro** panel a donde está este, y el foco no se
mueve. Es la forma más rápida de preparar una copia: {{cmd:pane.copy}} no
pregunta hacia dónde, así que preparar una transferencia *es* poner el otro
panel en su sitio, y esto lo pone sin que tengas que abandonar el origen.
{{cmd:pane.pull}} es el mismo gesto al revés: el panel con el foco se va a
donde está el otro.

{{cmd:pane.mirror-target}} manda lo que está **bajo el cursor**: si es una
carpeta, el otro panel entra en ella; si no lo es, la ubicación de este panel,
que es lo mismo que {{cmd:pane.mirror}}. Sirve para mirar dentro de un
directorio sin salir de donde estás. Sobre la fila `..` manda esta ubicación,
no la del padre: esa fila no es el operando de nada.

{{cmd:pane.send-right}} y {{cmd:pane.send-left}} nombran un **lado** de la
pantalla, no el otro panel: la ubicación viaja hacia donde apunta la flecha.
Si hay un panel a ese lado del que tiene el foco, ese va a donde está este; si
no, es este el que va a donde está su vecino del lado contrario. Con dos
paneles, el de la derecha acaba siempre donde está el izquierdo y al revés,
tenga el foco quien lo tenga, y el foco no se mueve. Lo que viaja es la
ubicación del panel, no lo que hay bajo el cursor. Paneles apilados uno encima
de otro no tienen lado, y lo dicen.

Ninguno de ellos dice nada cuando los dos paneles ya están en el mismo sitio.

## Andar los dos a la vez

{{cmd:pane.sync-nav}} enciende la navegación **sincronizada**: mientras está
puesta, cada sitio al que vas con el panel del foco lo repite el otro. Sirve
para recorrer dos árboles que deberían parecerse —una copia y su original, dos
ramas del mismo proyecto— sin ir moviendo los dos a mano.

Encenderla no mueve nada: alinea la SIGUIENTE navegación, no la actual. Poner
los dos donde estás ahora mismo ya tiene su gesto, que es {{cmd:pane.mirror}}.

Se espeja lo que sale del panel con el foco, y da igual cómo salgas de él: una
flecha, una miga, el historial o un salto desde la paleta. Lo que el otro panel
hace **no** entra en su propio historial, porque no es un paso que tú dieras
ahí: su «atrás» sigue contando tu recorrido, no el eco. Y si el otro ya está
donde vas, se queda quieto en vez de re-listar y deslizarte el cursor por nada.

Con tres o cuatro paneles, «el otro» es el **destino designado**, el mismo que
usa {{cmd:pane.copy}}; sin ninguno designado no hay a quién espejar y no pasa
nada.
No ha fallado nada que hubieras pedido, y relistar un panel para nada le
movería el listado por debajo del cursor.

{{cmd:pane.swap}} los intercambia, que es como se invierte el sentido de una
copia sin navegar a ningún sitio. No toca el disco: no se relee ningún listado,
no hay nada que pueda fallar, y las marcas, el filtro, el orden, el cursor y el
historial de cada panel viajan con él, porque lo que se mueve es el panel
entero y no un listado reconstruido. El foco se queda en el mismo **lado** de
la pantalla a propósito: llevarlo con el contenido te dejaría mirando
exactamente el mismo listado y llamándolo intercambio.

Reflejar hacia un host en el que no has estado conecta y pregunta por su clave
igual que lo haría llegar andando. La pregunta es del panel que VIAJA, que con
un espejo no es en el que estás sentado. Si al destino no se llega, el panel se
queda donde estaba y el motivo sale por la barra de estado.

Un panel que enseña los resultados de una búsqueda viva no tiene ubicación que
dar: el directorio que hay detrás es la raíz por la que anduvo la búsqueda, no
la lista que estás leyendo, así que el gesto se rechaza y lo dice, en vez de
adivinar. El veto es solo del panel del que sale la ubicación: mandarle una
ubicación ENCIMA a un panel de resultados sí vale, y el listado real que llega
lo saca del modo búsqueda.

# Elegir una unidad

{{cmd:pane.select-drive}} abre un picker de los volúmenes del host para el
panel **con foco**; {{cmd:pane.select-drive-left}} y
{{cmd:pane.select-drive-right}} abren el mismo picker para un **lado** de la
pantalla en su lugar — el panel que haya ahí dibujado, sin importar cuál tenga
el foco. `Alt+F1`/`Alt+F2` de Total Commander funcionan así desde Norton
Commander, y los dos presets que los importan mantienen el mismo reparto.
Enter manda ese panel al punto de montaje resaltado.

Cada fila muestra la etiqueta cuando el filesystem tiene una, el punto de
montaje, el tipo de filesystem, y espacio libre de total — un montaje que el
host no pudo consultar a tiempo aparece como desconocido en vez de como cero,
que se leería como lleno en lugar de sin respuesta. La lista es una foto
tomada al abrir el picker: no crece, no encoge ni vuelve a comprobar el
espacio libre mientras la miras, el mismo contrato que ya cumplen
{{cmd:pane.history}} y {{cmd:pane.hotlist}}. Una tecla dentro del picker
alterna entre la lista de cada día y todos los montajes del host, sistemas de
archivos de sistema incluidos, y el pie dice en cuál de los dos estás.

## Expulsar una unidad

En Linux, la tecla que quita un favorito de su lista expulsa en esta el
volumen resaltado: primero pregunta, e Intro cancela — solo la tecla de aprobar
(`y`) expulsa. Expulsar desmonta la unidad y la apaga a través de UDisks, como
hace el escritorio, y tarda unos segundos o, con mucho pendiente de escribir,
minutos: sigue trabajando mientras tanto, y sácala cuando la línea de estado
diga que puedes. Un panel que estaba dentro pasa a la carpeta que la contenía.
Si otra parte de la misma unidad sigue montada, el volumen se desmonta pero la
unidad sigue encendida, y la línea de estado dice que aún no la saques.
Solo se expulsan unidades extraíbles; un disco fijo, un montaje de red o una
unidad que algo aún tiene abierta lo dice y se queda como estaba.

# Repartir la pantalla

Los paneles se pueden redimensionar y cerrar. {{cmd:layout.grow}} y
{{cmd:layout.shrink}} le dan o le quitan sitio al panel enfocado, y
{{cmd:layout.equalize}} los devuelve a todos al mismo tamaño, y
{{cmd:layout.flip}} gira el reparto del enfocado: lado a lado pasa a uno
encima del otro, y al revés. Con el ratón, un panel se mueve arrastrándolo
por su título y soltándolo sobre otro: a uno de sus lados, o en el centro
para unirse a él como pestaña; mientras se arrastra, se marca dónde caería.
Los tamaños y los sitios se recuerdan al cerrar —la ventana y la terminal,
cada una los suyos— hasta que se elige otra disposición con
{{cmd:layout.pick}}.
{{cmd:layout.close-slot}} cierra el enfocado, y **se niega a cerrar el
último**: una pantalla sin ningún listado no es un layout, es un cuelgue con
bordes.

{{cmd:layout.focus-next}} y {{cmd:layout.focus-prev}} recorren los paneles.
Con dos hacen lo mismo que {{cmd:pane.switch}}; existen para cuando haya más.
{{cmd:layout.set-target}} fija cuál es el destino de una copia. Con dos
paneles el destino ya es el otro y no cambia nada — es para el día en que
haya más de dos y no se pueda desempatar solo.

{{cmd:layout.split-h}} parte el panel enfocado en dos lado a lado y
{{cmd:layout.split-v}} lo parte arriba y abajo. El panel nuevo nace en el
mismo directorio, ya lleno, y se queda con el foco: partir es pedir sitio para
trabajar en él. A partir de tres paneles, cuál es el destino de una copia deja
de ser obvio — para eso está {{cmd:layout.set-target}}, y el destino designado
se marca en el borde del panel.

{{cmd:layout.places}} abre a la izquierda un panel con tus unidades y tus
favoritos, y `Enter` sobre una fila lleva ahí al **listado enfocado**: es un
mando, no un panel con directorio propio. La segunda pulsación se lleva el
teclado al panel; la tercera lo cierra. Las unidades se piden al abrirlo y al
desplegar su sección, nunca por reloj: preguntarle el espacio libre a cada
filesystem cada pocos segundos se nota en un disco de red.

Un favorito cuya ruta ya no vale sale marcado con `!` y atenuado, no
desaparece — un favorito que se esconde solo es un fallo de configuración que
no puedes ver. El motivo lo dice la barra de estado al pulsarlo.

{{cmd:layout.preview}} abre a la derecha un visor que **sigue al cursor** del
listado activo: mover el cursor cambia lo que enseña, sin pulsar nada. Es el
mismo visor de {{cmd:pane.view}} —mismas teclas, mismos encodings, mismo hex—
metido en un hueco en vez de ocupar la pantalla.

Un directorio no se lee: la caja dice que lo es. Un fichero que no se puede
leer tampoco pregunta nada — el motivo se pinta dentro, porque un panel que
sigue al cursor no puede abrir un diálogo por cada tecla que bajas. Y un visor
acoplado que no se ve —detrás de una pestaña, o sin sitio— no lee NADA.

{{cmd:layout.processes}} abre un panel con una fila por tarea en marcha: su
barra, por dónde va, y cancelar la fila bajo el cursor. La franja de tareas del
pie no se va — el panel es lo que se abre para **actuar** sobre una tarea, no
para mirarla. Toma el teclado al abrirse y la segunda pulsación lo cierra: al
revés que el visor acoplado, y a propósito, porque lo abriste para pulsar algo
dentro.

No hay pausa. El protocolo tiene cancelar y nada más, y un control que no hace
lo que dice es peor que un control que falta.

{{cmd:layout.log}} abre el registro de esta sesión: lo que norte va anotando
mientras trabajas, en la propia terminal. Es lo que contesta «¿y por qué ha
fallado eso?» sin salir a buscar un fichero — una conexión que se cae deja en la
barra un «permiso denegado» que no dice nada, y aquí al lado está el motivo
exacto.

`e`, `w`, `i`, `d` y `t` eligen hasta qué nivel se enseña, de errores a todo; `/`
filtra por texto, y busca también en el nombre del módulo, que es media búsqueda
real. Las flechas y las páginas se despegan del final para que puedas leer
mientras siguen llegando líneas, y `Fin` vuelve a pegarse. `Esc` devuelve el
teclado sin cerrar el panel.

{{cmd:layout.disk-map}} abre el mapa de disco: de qué está hecho el directorio
que estás mirando, con un rectángulo por hijo y del tamaño que ocupa. Es la
respuesta a «¿en qué se me ha ido el sitio?», que un listado ordenado por tamaño
no contesta — ahí un directorio pesa lo que pesa su nodo, no lo que hay dentro.

Las flechas se mueven de rectángulo en rectángulo y {{cmd:nav.enter}} entra en el
elegido, que es como se baja hasta el que ocupa. Un clic hace lo mismo sobre el
rectángulo que pulses. `Esc` devuelve el teclado sin cerrar el panel.

Medir un árbol grande tarda, así que el mapa se va pintando mientras se mide y
dice cuándo ha terminado. Lo que no se pudo leer entero sale marcado con `≈` en
vez de contarse como cero: es una cota inferior y se declara, porque un
rectángulo pequeño que en realidad es enorme es peor que uno que admite no
saberlo. Y si el directorio tiene más hijos de los que caben, los que viajan son
los **más grandes** — los que un mapa existe para enseñar.

Pedir más detalle sube el nivel de verdad, no solo el filtro: los mensajes de
depuración no existen hasta que los pides, así que aparecen de ahí en adelante y
no hacia atrás. Bajarlo otra vez **no** deja de guardarlos, para que ir y volver
no te borre justo el rato que estabas mirando; el título dice qué se está
guardando cuando es más de lo que se enseña, y cerrar el panel lo devuelve a su
sitio. El panel guarda las últimas dos mil líneas y dice cuántas ha tirado.

Con `ntc --socket`, el daemon es **otro proceso**: los providers, el journal, la
política y el motivo por el que una conexión no llegó a abrirse están del otro
lado del socket, y el registro de esta terminal solo tiene lo de esta terminal.
Así que el panel pide también el suyo y los junta por hora, con un filete al
margen en las líneas que vienen de él. `s` recorre las tres vistas —esta
terminal, el daemon, las dos— y solo se ofrece cuando hay un daemon que sirva su
registro; uno que se compiló sin él lo dice, en vez de dejarte creer que la
mitad interesante no ocurre. Subir el nivel se lo pide también a él, y ahí hay
una diferencia que la barra de estado te avisa: su anillo es de **todos** sus
clientes, no baja nunca, y cerrar este panel tampoco lo baja. Las cuentas de
líneas perdidas van por separado —las de aquí y las suyas no significan lo mismo
y no se suman.

El detalle, en cambio, es **solo de norte**. Las bibliotecas que norte usa por
dentro para hablar con un servidor escriben, a ese nivel, el contenido de lo que
mandan — incluida tu contraseña antes de cifrarla. Así que sus mensajes se
quedan siempre en avisos y errores, que es lo que explica un fallo, y ninguna
tecla de este panel puede subirlos. El fichero al que apunta `norte paths` lleva
las de todos a ese nivel, y la misma cota vale al otro lado: el anillo del
daemon la aplica en el proceso que lo tiene, que es donde tiene que estar.

{{cmd:layout.terminal}} abre un terminal en un panel, debajo de los listados,
con un shell en el directorio del panel que tuviera el foco. Es el único panel
que se queda las teclas **de verdad**: los demás entienden las teclas de norte,
y éste se las pasa todas al shell, porque dentro de un shell `tab`, las flechas
y `ctrl+c` significan lo que el shell diga.

Por eso hay una tecla que no le llega nunca: la misma con la que has entrado.
Pulsarla otra vez devuelve el teclado a los listados y **deja el shell vivo**,
con lo que tuvieras a medias. No lo cierra: cerrar el panel es
{{cmd:layout.close-slot}}, y eso sí mata el shell.

Si tu preset ata este comando a una secuencia de dos teclas en vez de a una
sola, el panel se abre pero no toma el teclado, y no es un fallo: para salir
haría falta reconocer esa secuencia dentro del shell, y eso obliga a robarle su
primera tecla justo donde la estás escribiendo. Antes un panel del que se puede
salir que uno del que no.

Es un panel, no el shell de {{cmd:app.toggle-panels}}: aquel se queda la
pantalla entera y sigue al panel; éste se ve **a la vez** que los listados y,
de momento, no los sigue.

Está en los dos sitios, la terminal y la ventana, con el mismo shell y la misma
rejilla por dentro. Sobre un panel remoto se niega a abrirse y lo dice: un shell
se sienta en un directorio del sistema de ficheros, y en un `sftp://` no hay
dónde sentarlo.

El panel tiene **varios shells**. {{cmd:terminal.new}} arranca otro y lo trae
delante; {{cmd:terminal.next}} y {{cmd:terminal.prev}} pasan de uno a otro;
{{cmd:terminal.close}} cierra el de delante y mata su shell. El borde de arriba
del panel lleva cuatro botones, `[+]` nueva, `[▾]` elegir shell, `[✎]`
renombrar y `[✕]` cerrar, para el ratón y para cualquier preset. Con dos o más
shells, el panel las lista a su derecha, como VS Code; un clic trae una
delante, y un `●` marca la que escribió mientras mirabas otra. Un shell que termina bien sale de la lista; uno que termina con
error se queda, enseñando su última pantalla y el código, hasta que lo cierras.

{{cmd:terminal.rename}} le pone nombre al de delante (un nombre vacío devuelve
el automático: el título que pone el programa, o el nombre del shell), y
{{cmd:terminal.decorate}} le da icono y color. Esas dos y
{{cmd:terminal.new-profile}} no tienen tecla en ningún preset: dentro del panel
cada tecla que se asigna es una tecla que se le quita al shell. Están en el
menú y en la paleta.

Qué shells ofrece {{cmd:terminal.new-profile}} se escribe en `terminal.toml`,
junto a `norte.toml`:

```toml
default = "fish"

[[shell]]
name = "fish"
program = "/usr/bin/fish"
args = ["-l"]
icon = "terminal"   # terminal, code, server, debug, package, star
color = 4           # de 1 a 6, lo pinta el tema
```

`program` tiene que ser una ruta absoluta. Un `terminal.toml` dentro del
directorio `.norte` de un proyecto se ignora: un repositorio no elige qué
programas ejecuta norte.

{{cmd:layout.timeline}} abre el historial: qué se ha hecho en esta
máquina, de lo más reciente hacia atrás, con la hora, quién lo hizo —tú, un
agente o una extensión, y lo dice el color del punto—, el verbo y sobre qué. Un
lote sale como **una** fila y dice cuántas entradas trae, porque se deshace
entero o no se toca. Llegar al final pide más historia; no se carga entera al
abrir.

Señalar una fila e {{cmd:dialog.confirm}} pregunta si deshacer **lo tuyo
posterior a ella**. La fila que señalas se queda: es el estado al que quieres
volver, no la primera víctima. La pregunta lleva la cuenta antes de que
respondas, y en tres números que no se suman: lo que se va a deshacer, lo que se
va a saltar —lo que no tiene vuelta, lo que ya deshiciste— y lo que no es tuyo,
que este deshacer no toca (lo de un agente se deshace desde su propia pantalla).
Si por encima de esa fila no hay nada tuyo que deshacer, no se abre ningún
diálogo y se dice: preguntar por algo que no va a pasar enseña a decir que sí
sin leer.

Deshacer corre como una tarea, con su progreso y su cancelación, y va en orden
inverso parando en cuanto algo no cuadre —si un fichero ya no está donde estaba,
para ahí y te lo dice, en vez de seguir adivinando—. Lo que no tiene vuelta no
se inventa: se cuenta y se salta.

No tiene atajo de teclado en ningún preset, y es a propósito: los `alt+letra`
de paneles están ocupados y no queda ninguno libre en los siete, así que atarlo
en unos sí y en otros no sería una función que la mitad de los lectores no
tendría. Está en la barra de paneles —que los lleva todos— y en el menú Ver.

{{cmd:app.undo}} deshace tu **última** operación sin abrir el historial: la
misma pregunta, con los mismos tres números, sobre lo más reciente que hiciste.
Nada cambia hasta que respondes.

{{cmd:layout.metadata}} abre a la derecha un panel de detalles que también
sigue al cursor: nombre, clase, tamaño, cuándo se modificó y lo que el provider
ya hubiera dicho de la entrada. Para eso no lee **nada** —todo lo que enseña
vino con el listado—, así que bajar por un directorio con él abierto no cuesta
ni una petición.

{{cmd:layout.pick}} lista las disposiciones: las cinco que norte trae
—**orthodox** (los dos listados de siempre), **simple** (un listado),
**krusader** (dos listados y el sidebar de sitios), **explorer** (un listado,
sitios, visor acoplado y procesos) y **full** (todo a la vez)— y las que tengas
guardadas en `layouts/`, dentro de tu directorio de configuración. Cada fila
dibuja cómo quedaría la pantalla, sacado de la propia disposición y no de una
imagen guardada al lado, así que el dibujo no puede quedarse viejo.

El nombre de una disposición y el de un preset de teclas son dos ajustes
distintos. `krusader` es los dos, y elegir la **disposición** mueve paneles sin
cambiar ni una tecla; las teclas son `[keymap] preset`. El diálogo lo dice en
su pie, para que la coincidencia sea una comodidad y no una trampa.

Un fichero tuyo gana al de fábrica con el mismo nombre: `layouts/simple.toml`
es lo que carga `simple`. Borra el fichero y vuelve el original. `--layout
<nombre>` elige una para un solo arranque, sin tocar tu configuración.

# El árbol de directorios

{{cmd:pane.tree}} abre una columna a la izquierda con el árbol que cuelga del
directorio que estás mirando. `⏎` sobre una rama la despliega y manda el listado
ahí: ver qué hay dentro y estar dentro son la misma respuesta.

Se lee **por ramas**: abrir una lista ESE directorio y nada más. Un árbol que se
leyera entero tardaría minutos en una carpeta grande y mucho más en un remoto, y
lo que lleva dentro no cambia por plegarlo — así que plegar y volver a abrir no
cuesta otro viaje.

Solo salen directorios. Un árbol con ficheros sería un segundo listado peor que
el que ya tienes al lado; lo que este panel contesta es cómo está organizado
esto.

Tres pulsaciones, como el panel de sitios: la primera abre y se lleva el
teclado, la segunda lo vuelve a coger si lo habías soltado, la tercera cierra.
