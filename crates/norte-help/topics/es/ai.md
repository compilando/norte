+++
id = "ai"
title = "IA: proveedores, renombrado, búsqueda"
tags = ["doing"]
see_also = ["finding", "agents", "settings"]
commands = ["pane.ai-rename", "pane.organize", "pane.semantic-search"]
context = ["dialog.ai-rename", "dialog.semantic-search"]
+++
Las dos están APAGADAS hasta que las enciendes, y las dos van en dos pasos:
pides, te dan algo que mirar, y solo entonces pasa algo. Esa forma es lo
importante: un modelo es un motor de sugerencias, y una sugerencia que no
puedes inspeccionar antes de que aterrice es simplemente una acción que no
tomaste tú.

# Renombrar un directorio entero

{{cmd:pane.ai-rename}} pide una instrucción en tus palabras —*numéralos por
fecha*, *quítales el sufijo de descarga*— y vuelve con un **plan**: el nombre
viejo y el nombre propuesto, par a par.

A esas alturas no se ha renombrado nada. Aceptar el plan envía los movimientos,
cada uno una operación normal con su camino de confirmación, su entrada de
diario y su deshacer. Descartarlo no cuesta nada y deja el directorio intacto.
Un plan que no propone nada lo dice, en vez de enseñarte una lista vacía que
tengas que interpretar.

> ⚠ Lo que sale de tu máquina es la instrucción y los nombres de ese directorio. El contenido de los ficheros no; pero un nombre de fichero suele ser lo más revelador de los dos.

El plan se valida antes de que lo veas: los nombres que propone son segmentos
sueltos, no rutas, así que un plan no puede salirse del directorio por el que
se preguntó — y el que lo intenta se rechaza entero, jamás a medias.

# Organizar un directorio

{{cmd:pane.organize}} es el mismo trato con una libertad más: el destino puede
llevar **carpetas**. El plan vuelve como un árbol —lo que se va a crear, lo que
ya estaba, y qué acaba dentro de cada cosa— porque lo que cambia aquí es la
forma del directorio, y una lista de cuarenta movimientos no deja verla.

Encima del árbol va el recuento: cuántas carpetas crea y cuántos ficheros
mueve. Y no se puede aprobar sin haber llegado al final: si el árbol no cabe,
hay que recorrerlo.

Aplicarlo es **un solo lote**: se crean las carpetas que falten y se mueve todo
bajo el mismo identificador, así que deshacerlo devuelve los ficheros y se
lleva las carpetas que nadie más llenó — en un paso, no en cuarenta.

Un plan también lo puede proponer una extensión del tipo `organizer`, y aparece
en la paleta con su rótulo. Se revisa y se aplica exactamente igual: lo que
hace segura la operación no es de dónde salieron los nombres.

# Buscar por significado

{{cmd:pane.semantic-search}} acepta una pregunta en vez de un patrón y contesta
desde el índice local: lo que se haya indexado y solo eso. Los hits vuelven
ordenados por afinidad, y elegir uno te lleva a donde vive.

Complementa a la búsqueda de siempre, no la sustituye: `*.rs` es trabajo de un
glob, y *aquello del backoff de reintentos* no lo es. De eso va [[finding]].

# Proveedores y claves

Un proveedor es el modelo que hace el trabajo: uno en la nube con tu propia
clave — Anthropic, OpenAI, Google Gemini, OpenRouter, Mistral, Groq,
DeepSeek, xAI o cualquier servicio compatible con OpenAI — o uno en esta
máquina sin ninguna (Ollama, LM Studio, cualquier servidor local). **Google
Vertex AI** tampoco lleva clave: norte se la pide a `gcloud auth
print-access-token`, así que entra antes con `gcloud auth login` y pon tu
proyecto en la dirección en lugar de `PROJECT-ID`. Se añaden en Ajustes (F11) → **IA** — en
la terminal, `ctrl+a` desde Ajustes abre esa sección. Puedes tener varios.

El diálogo del proveedor pide un nombre, una dirección, un modelo y la clave.
**Probar** le pide al proveedor sus modelos: vuelve la lista y eliges uno, o
dice por qué no — clave mala, inalcanzable, demasiado lento. Una prueba no
envía nada de tus ficheros.

La clave va al daemon, que la guarda en el llavero del sistema (en
`secrets.age` donde no lo hay). Nunca se escribe en `norte.toml`, no se vuelve
a mostrar — solo puntos — y la fila del proveedor dice dónde vive. En una
máquina sin llavero, `secrets.age` necesita antes una contraseña: define
`NORTE_SECRETS_KEY`, o ponla en `secrets.key` (modo 0600) en la carpeta de
configuración de norte.

Tres **papeles** deciden qué proveedor hace qué: el asistente, leer
documentos y la búsqueda semántica. Cada proveedor dice además si lee PDF e
imágenes; *lo que diga su tipo* acierta con los conocidos. *Respuesta más
larga* pone tope a lo que puede producir cualquier petición.

# Qué está encendido, y qué no sale nunca

Tres ajustes, y no son la misma perilla:

| Ajuste            | Qué decide                                              |
|-------------------|---------------------------------------------------------|
| activado          | apagado por defecto: sin él la IA no hace nada          |
| solo local        | rechaza cualquier proveedor que no esté en esta máquina |
| prefijos negados  | subárboles cuyos nombres y contenidos no llegan a un proveedor |

*Solo local* es una barrera dura en el core, no una cortesía del proveedor: uno
que se declare local sin serlo se rechaza ahí. *Prefijos negados* compara
segmentos de ruta y no prefijos de cadena — negar `~/.ssh` no niega de rebote
`~/.sshfs`, y lo que cuelga de un subárbol negado queda negado también.

Los dos primeros son interruptores en Ajustes → IA; los prefijos negados se
escriben en `norte.toml` bajo `[ai]`, de eso va [[settings]]. Un rechazo
dice cuál de los tres paró la petición, porque «la IA falló» no es algo sobre
lo que puedas actuar.

# Órdenes, scripts y ficheros nuevos

El asistente puede ejecutar una orden, o un script entero (`sh`, `python`,
`powershell`), cuando dices que sí en su tarjeta. La tarjeta enseña cada
línea que se ejecutaría, y las primeras líneas de cualquier fichero que una
orden ejecute; un script pregunta siempre y nunca ofrece *siempre*. Sabe qué
herramientas comunes hay instaladas, así que elige lo que hay.

Por defecto una orden **escribe en `$OUT`**, una carpeta temporal privada:
al terminar bien (salida 0; una orden que falla no añade nada), lo que dejó ahí entra en la carpeta como ficheros nuevos —nunca
encima de un nombre que ya existe— y el asistente muestra *N nuevos:* y sus
nombres con **Deshacer**, que los retira todos de una vez con la misma
confirmación del journal. En Linux con `bwrap` la carpeta queda de solo
lectura mientras tanto; la tarjeta avisa cuando nada aísla la orden. Una
orden que el modelo marca para escribir en el sitio dice, en su tarjeta, que
no se puede deshacer.

Una imagen o un PDF demasiado grande para el modelo, o en un formato que no
acepta, no se envía: al asistente se le dice que haga antes una copia más
pequeña en `$OUT`.

# Paneles y menciones con @

Cada panel lleva su número en la cabecera (`@1`, `@2`…), y encima de la
entrada del asistente ves en qué paneles trabaja el próximo mensaje. Sin
`@`, trabaja en el panel activo y en el otro. Para cualquier otra cosa,
nómbrala:

- `@3`, `@left`, `@right`: un panel abierto.
- `@informe.pdf`, `@fotos/`: un fichero o carpeta del panel activo.
  Nombrar un fichero es consentir que su contenido se envíe, sin tarjeta.
- `@/srv/datos`, `@~/Descargas`: cualquier otra ruta.

`@` abre una lista con los paneles y lo que hay en la carpeta; `@file`,
`@folder` y `@pane` la acotan, y Tab completa. En el terminal, «panel 2»
se convierte en `@2` al escribirlo. Las palabras tras `@` van en inglés en
cualquier idioma. Así, «descomprime @fotos.zip en @2» es un solo mensaje.

> 💡 Esto no es lo mismo que un agente pilotando norte desde fuera. Aquello es otra puerta, con sus propias aprobaciones y su propio deshacer, y está en [[agents]].

# Preguntar por norte

Pregunta «¿qué tecla abre la terminal?» y el asistente responde desde estas
páginas de ayuda, con tus propias teclas. Lo hace solo cuando la pregunta
va de una tecla, una orden, un menú o un ajuste. Para asegurarte, escribe
`@norte` en el mensaje: «@norte ¿cómo comparo dos carpetas?». `@norte`
solo pregunta por dónde empezar. Una línea en la conversación dice qué
páginas acompañaron la pregunta. Un fichero llamado `norte` sigue siendo
tuyo: escríbelo `@./norte`.
