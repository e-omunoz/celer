# Guía de Celer

Esta guía recorre Celer de principio a fin: conectar, consultar, explorar tablas, editar datos y las herramientas
para entender una base de datos. Todo lo que aparece aquí también se encuentra desde la paleta de comandos
(**Shift Shift** o **Ctrl+K**) escribiendo parte de su nombre.

## Primeros pasos

Al abrir Celer por primera vez, una guía corta enseña la interfaz y puede crear una base de datos SQLite de ejemplo.
Puedes volver a verla desde la paleta: *Guía de inicio*.

La ventana tiene tres zonas:

- **Explorador** (izquierda, Alt+1): conexiones, bases de datos, esquemas, tablas, vistas, rutinas…
- **Pestañas** (centro): consolas SQL y tablas abiertas. Se pueden sacar a otra ventana (ver *Varias ventanas*).
- **Panel derecho** (Alt+7): el valor de una celda y la fila como formulario (*Valor / Registro* en su cabecera), y
  las herramientas que se abren desde la franja de la izquierda: el historial (Ctrl+Alt+E), la biblioteca de scripts
  (Alt+8), las variables (Alt+9) y el asistente de IA (Ctrl+Alt+I). Con una herramienta abierta, la cabecera dice
  cuál es.

**F6** lleva el foco al panel siguiente (explorador, editor, resultados, panel derecho) y **Mayús+F6** al anterior; el
panel se ilumina un momento y el foco vuelve a donde estaba en él. Si cierras un panel con el foco dentro, pasa al
editor o a los resultados. Los menús contextuales muestran a la derecha el atajo de cada acción (el que tengas en
*Ajustes › Atajos de teclado*), y las filas con › abren un submenú (con el ratón, o con → y ←).

## Conexiones

**Nuevo › Conexión** (Ctrl+Alt+N) abre el formulario. PostgreSQL, MySQL/MariaDB, SQL Server, SQLite y MongoDB son
nativos (MongoDB, ver [MongoDB](#mongodb)); Informix conecta por JDBC, por el Client SDK o por el driver IBM CLI (ver [Drivers de Informix](#drivers-de-informix)),
y cualquier otra base de datos entra por ODBC.

- **Entorno**: una sola fila del formulario, aparte de motor, servidor, usuario y base, reúne el entorno, *Solo
  lectura* y el *Color* de la conexión. El entorno es *Desarrollo*, *Pruebas*, *Preproducción*, *Producción* u
  *Otro…* (un nombre y un color tuyos). Todas
  las consolas y tablas de la conexión llevan una franja de ese color arriba y una etiqueta con icono y nombre en la
  barra de la consola y en la barra de estado; sus pestañas, su nodo del explorador y sus consolas en otras ventanas
  llevan el mismo color. Producción va en rojo y Preproducción en ámbar.
- **Producción** pide confirmación antes de un UPDATE/DELETE sin WHERE, DROP, TRUNCATE o ALTER, y avisa antes de una
  transacción abierta mucho rato. El formulario sugiere marcarla de solo lectura si solo vas a consultar. Un entorno
  propio puede tratarse como producción. Las conexiones marcadas como producción en versiones anteriores aparecen como
  Producción.
- **Solo lectura** rechaza en el núcleo cualquier sentencia que modifique datos.
- **Opciones avanzadas › Script al conectar**: sentencias que se ejecutan en cada conexión que abre Celer, también al
  reconectar (`SET search_path`, `SET LOCK MODE TO WAIT 10`, `SET NAMES`…).
- Las contraseñas se guardan en el almacén de credenciales del sistema operativo, nunca en un fichero.

### El formulario

- **URL JDBC**: pega una URL en este campo, o directamente en *Servidor*, y Celer reconoce el motor y rellena
  servidor, puerto, instancia o INFORMIXSERVER, base de datos, usuario, cifrado y los parámetros que entiende:
  `jdbc:sqlserver`, `jdbc:jtds:sqlserver`, `jdbc:informix-sqli`, `jdbc:ids` (Informix por DRDA), `jdbc:postgresql`,
  `jdbc:mysql`, `jdbc:mariadb` y `jdbc:sqlite`. Debajo resume lo que ha rellenado y lo que no usa. La contraseña de la
  URL no se copia nunca: escríbela en su campo.
- **Solo los campos que aplican**: la instancia solo en SQL Server, INFORMIXSERVER y el protocolo solo en Informix, el
  usuario y la contraseña desaparecen con la autenticación de Windows, el cifrado solo donde existe.
- **Cada campo dice lo que le falta o le sobra**, debajo: un puerto metido en el servidor (con un botón para
  separarlo), un puerto fuera de 1–65535, la base que exige DRDA, una cadena ODBC sin `DSN=` ni `DRIVER=`, unos
  parámetros extra que no son `clave=valor`… Con errores no deja guardar ni probar; los avisos (un nombre repetido)
  no bloquean.

### Probar conexión

**Probar conexión** enseña cada paso con su tiempo:

| Paso | Qué mira |
|---|---|
| Resolver el nombre | El DNS del servidor (o que es una IP) |
| Abrir el puerto | Que algo escucha en ese puerto, con 5 s de límite |
| TLS | PostgreSQL negocia el cifrado aquí; MySQL dice en su saludo si lo admite; SQL Server lo negocia dentro del inicio de sesión |
| Inicio de sesión | El login con el driver de verdad, y por qué vía (driver, protocolo, Java…) |
| Base de datos | Una consulta de prueba en la base elegida |

Si falla, dice qué significa y qué hacer (nombre que no resuelve o VPN caída, puerto cerrado, cortafuegos, usuario o
contraseña, base que no existe, certificado, `pg_hba.conf`, ERROR 1130 de MySQL…) y deja el error original del driver
para copiarlo.

Por un túnel SSH los dos primeros pasos son otros, y dicen cuál falló: **Túnel SSH** (entrar en el servidor SSH, y en
los saltos, con su clave de servidor y el método de autenticación) y **Reenvío a servidor:puerto** (que el servidor SSH
llega a la base). Después vienen el inicio de sesión y la base, como siempre.

### Túnel SSH

Para una base a la que solo se llega a través de un bastión, **Túnel SSH** (en PostgreSQL, MySQL/MariaDB, SQL Server e
Informix, también por DRDA y JDBC) hace que Celer entre por SSH y reenvíe un puerto local hasta el servidor:

- **Servidor SSH**, **Puerto** (22) y **Usuario SSH**. El *Servidor* y el *Puerto* de la base, arriba, son los que ve
  el servidor SSH: `localhost` es el propio servidor SSH.
- **Autenticación**: *Contraseña*, *Clave privada* (un fichero OpenSSH, PEM o PuTTY `.ppk`, o la clave pegada, con su
  *Frase de paso* si la tiene) o *Agente SSH* (Pageant o el agente de OpenSSH en Windows; `ssh-agent` en Linux y macOS).
- **Saltos previos** (opcional): otros servidores SSH que hay que cruzar antes, uno por línea y en orden
  (`usuario@servidor:puerto`), con la misma autenticación.
- La contraseña SSH, la frase de paso y la clave pegada se guardan en el almacén de credenciales del sistema, nunca en
  `connections.json`; al exportar sin contraseñas solo viajan servidor, puerto, usuario, método y la ruta de la clave.
- La primera vez que Celer ve un servidor SSH enseña su **huella** (`SHA256:…`) y no conecta hasta que pulsas
  **Confiar en esta clave**; la guarda en `known_hosts` de la carpeta de datos de Celer (también se fía de tu
  `~/.ssh/known_hosts`). Si un servidor conocido presenta otra clave, Celer no conecta y dice dónde está la guardada.
- Todas las sesiones de la conexión comparten un túnel. Si el bastión se reinicia o el túnel se corta, la siguiente
  consulta vuelve a abrir el túnel y la sesión, como con cualquier corte.
- Una instancia con nombre de SQL Server necesita su **puerto**: SQL Server Browser no cruza el túnel. Cancelar una
  consulta de Informix por SQLI puede no llegar al servidor por el túnel (usa datos urgentes de TCP).
- SQLite (un fichero de este equipo) y ODBC (la conexión la abre el driver del DSN) no tienen túnel: en ODBC se
  configura en el propio origen de datos.

### Organizar las conexiones

En el explorador:

- **Carpetas**, que se pueden anidar (`Clientes/Egarsat`): créalas con Ctrl+Mayús+N o el botón de carpeta, aunque
  estén vacías; renómbralas con F2 y arrastra conexiones y carpetas para moverlas. Al borrar una carpeta, su contenido
  sube un nivel.
- **Conexiones**: F2 renombra, Ctrl+D duplica (con la contraseña guardada), F4 abre sus propiedades y Supr la borra.
  Renombrar, mover y borrar se deshacen desde el aviso que aparece abajo.
- **Favoritas** (estrella o Ctrl+Mayús+F), arriba del todo; el botón del reloj lista las **recientes**.
- **Buscar** (Ctrl+F, o empezar a escribir en el árbol): cada palabra se busca en el nombre, servidor, puerto, base,
  usuario, carpeta y motor (`pg`, `sqlserver`, `ifx`…). Los filtros rápidos dejan ver solo las favoritas, las
  conectadas, las de producción o las de un motor.
- **Orden** manual (arrastrando) o alfabético, desde el botón de opciones o el menú del fondo del explorador.
- **Exportar e importar** las conexiones (todas, una carpeta o una) en un JSON, para compartirlas o llevarlas a otro
  equipo; al importar no se repiten las que ya existen. De entrada va **sin contraseñas** (el fichero de siempre) y
  Celer las pide al conectar. Con **Incluir contraseñas** viajan también la contraseña de la base, las del túnel SSH
  (contraseña, frase de paso y clave pegada) y los parámetros secretos de la cadena ODBC y de *Parámetros extra*:
  - Hay que escribir dos veces una **contraseña del fichero** (8 caracteres o más); Celer cifra con ella los secretos
    (Argon2id + AES-256-GCM) y el fichero dice arriba que lleva contraseñas cifradas. Sin ella no se pueden recuperar.
  - **Sin cifrar** existe, pero solo marcando que entiendes que cualquiera que lea el fichero podrá usarlas.
  - Al importar un fichero con contraseñas cifradas, Celer pide su contraseña: si no es la correcta no importa ningún
    secreto y deja volver a intentarlo, o **Importar sin contraseñas**. Los secretos van al almacén de credenciales
    del sistema, nunca a `connections.json`, y las conexiones conectan sin volver a escribir nada.
- **Varias a la vez**: Ctrl+clic (⌘+clic en macOS) añade o quita una fila, Mayús+clic selecciona un rango tal como se
  ve en el árbol y Ctrl+Mayús+clic lo añade a lo que ya había; con el teclado, Mayús+flechas (y Mayús+Inicio/Fin)
  amplían la selección y Ctrl+A selecciona todas las filas visibles del mismo tipo que la que tiene el foco (todas las
  conexiones, todas las carpetas, todas las tablas…). Esc deja solo la fila con el foco. El menú contextual, Supr,
  Ctrl+C y Ctrl+Mayús+F actúan entonces sobre toda la selección y dicen cuántas son («Eliminar 3 conexiones»).
  - Conexiones y carpetas se seleccionan juntas: conectar, desconectar, favoritas, exportar, copiar nombres, moverlas
    (arrastrando la selección o con «Mover a…» del menú), crear una carpeta con ellas y eliminarlas con una sola
    confirmación y un solo *Deshacer*. Conectar, desconectar y exportar incluyen lo que hay dentro de las carpetas
    seleccionadas.
  - Los accesos de **Favoritas** van aparte: Supr los quita de favoritas, nunca borra las conexiones.
  - Los objetos de la base (tablas, vistas…) también van aparte: copiar sus nombres y generar un SELECT o un
    SELECT COUNT(*) de cada tabla; arrastrarlos al editor escribe sus nombres.
  - Si haces Ctrl+clic en una fila de otro grupo (un objeto con conexiones seleccionadas, por ejemplo), la selección
    empieza de nuevo en ella.
- Todo está en el menú contextual (también con la tecla Menú o Mayús+F10), con su atajo al lado.

**Importar conexiones ›** (en *Nuevo* y en el botón de opciones del explorador) trae un fichero exportado por Celer o
las conexiones de **DBeaver** o de **DbVisualizer** de este equipo; también desde la paleta. Las de DBeaver y DbVisualizer llegan con carpetas y marcas
de producción. Las contraseñas guardadas en DBeaver solo se traen si marcas **Importar también las contraseñas
guardadas** (desmarcada de entrada): solo entonces, y al pulsar *Importar*, Celer lee el fichero cifrado de credenciales
de DBeaver; al listar las conexiones no lo abre. La URL JDBC de cada conexión se lee entera, como en el campo **URL
JDBC** del formulario: servidor, puerto, base, instancia de SQL Server (también `jdbc:sqlserver://;serverName=…`),
`informixserver`, protocolo de Informix (`jdbc:ids` es DRDA), cifrado y certificado, y lo que el driver entiende como
*Parámetros extra*. Las propiedades del driver que guarda DBeaver se suman a las de la URL en todos los motores. Un
campo vacío en la herramienta no pisa lo que dice la URL; en una URL con varios servidores Celer usa el primero, y la
lista avisa de lo que no se ha podido traer. El **túnel SSH** de una conexión también se trae (servidor, puerto,
usuario y método; de DbVisualizer, también los saltos); de DBeaver, el usuario y la contraseña SSH vienen con las
contraseñas guardadas.

### Conectar rápido

- Una consola conecta **en segundo plano** en cuanto se abre: la primera ejecución no espera al login. Si la conexión
  no pide contraseña, también se conecta sola.
- Cada sesión entra **directamente en su base de datos y con su modo de transacción**, sin `USE` después.
- Las conexiones de sesiones cerradas sin nada propio (una tabla, un recuento) quedan **libres unos minutos** para la
  siguiente con la misma configuración. Nunca una con transacción, tablas temporales o `SET` propios.
- El tiempo de conexión sale en el tooltip de la conexión y de la pestaña.

### Reconexión

Una conexión puede caerse con el equipo suspendido, un corte de VPN o un servidor que cierra las sesiones paradas.
Celer lo detecta y vuelve a conectar solo:

- Una sesión que lleva más de un minuto parada hace una comprobación barata antes de usarse (y también al volver a
  la ventana de Celer); además, el sistema mantiene vivas las conexiones de SQL Server, PostgreSQL y MySQL con
  keepalive de TCP. Si la conexión no contesta en segundo y medio (un cortafuegos o un servidor que la cortó sin
  avisar), Celer no espera más: abre otra y la consulta sigue, salvo que la sesión tenga algo que perder.
- **Mantener viva la conexión** (*Opciones avanzadas* del formulario): si el servidor corta las sesiones paradas
  (Informix con un tiempo de inactividad, un cortafuegos), pon a los cuántos minutos lo hace y Celer comprobará las
  sesiones paradas un poco antes, para que no lleguen a cortarse. Desactivado (0) por defecto.
- Mientras abre la conexión nueva, la pestaña lo dice («Ejecutando… · Reconectando…») y su punto late en ámbar.
- Al volver de una suspensión o de un corte de red, Celer comprueba todas las sesiones abiertas.
- Si se cortó y no había nada que perder, la consulta sigue en la conexión nueva y la salida lo dice («Conexión
  recuperada…»). Una sentencia que modifica datos no se repite nunca, porque no se sabe si llegó a ejecutarse: Celer
  vuelve a conectar y te lo dice.
- **Si había una transacción abierta, tablas temporales o `SET` de la sesión, no se reconecta en silencio**: la
  sentencia no se ejecuta, la consola avisa de lo que se ha perdido (el servidor ya ha deshecho la transacción) y un
  COMMIT pendiente da error en lugar de fingir que guardó.
- Los fallos pasajeros al conectar (red que vuelve, servidor arrancando, errores transitorios de Azure) se reintentan
  con espera.
- El punto de la conexión en el explorador y en la pestaña dice el estado: ámbar que late mientras conecta, ámbar
  fijo si se reconectó, rojo si se perdió estado o no hay conexión; el tooltip lo explica.

**Desconectar** (menú de la conexión) cierra todas sus sesiones. Si hay una transacción abierta pregunta Commit,
Rollback o Cancelar; si hay cambios sin guardar en una tabla o una exportación en curso, lo pregunta antes.

## La consola SQL

**Ctrl+Mayús+L** abre una consola en la conexión seleccionada.

| Atajo | Qué hace |
|---|---|
| Ctrl+Intro | Ejecuta la sentencia bajo el cursor (o la selección) |
| Ctrl+Mayús+Intro | Ejecuta el script entero |
| Ctrl+Mayús+E | Plan de ejecución |
| Ctrl+F2 | Detiene la ejecución |
| Ctrl+Alt+L | Formatea el SQL |
| Ctrl+clic, F4, Ctrl+B | Abre la tabla bajo el cursor |

- **Autocompletado**: tablas después de `FROM`/`JOIN`, y `alias.` o `esquema.` acotan la lista. En `WHERE`, `AND`/`OR`,
  `ON`, `GROUP BY`, `ORDER BY`, `HAVING`, `SET`, la lista del `SELECT` o las columnas de un `INSERT INTO t (…)`, salen
  primero solo las columnas de las tablas que nombra la sentencia (con su alias al lado), por encima de palabras clave,
  funciones y nombres de tabla (estos detrás, para añadir un `JOIN`); vale aunque el `FROM` esté después del cursor.
  Se reconocen alias, nombres entre comillas, `esquema.tabla`, `bd.dbo.tabla` y el `bd:propietario.tabla` de
  Informix; cuenta solo la sentencia bajo el cursor y, dentro de una subconsulta, sus tablas primero y luego las de
  fuera. Sin ninguna tabla todavía (`SELECT |`) se ofrecen las columnas de todo el catálogo.
- **Plantillas**: escribe `sel`, `selw`, `ins`, `upd`, `cte`… y pulsa Tab; los campos enlazados se rellenan a la vez.
  Las tuyas se crean en *Ajustes › Plantillas*, donde puedes indicar su motor (o dejar que Celer lo detecte); las de
  otro motor salen en las sugerencias marcadas *otro motor* y al final.
- **Parámetros**: `:nombre`, `?` o `${nombre}` en una consulta abren un diálogo para darles valor antes de ejecutar.
- **Variables**: `${nombre}` con un valor guardado no se pregunta: se pone su valor (ver *Variables* más abajo).
  Tras escribir `${` el editor sugiere las variables con su valor, y al pasar el ratón por encima se ve cuál se usará.
- **UPDATE / DELETE sin WHERE** se subrayan mientras escribes y piden confirmación al ejecutarlos.
- **Transacciones**: *Auto* confirma cada sentencia; en *Manual* aparecen Commit y Rollback
  (Ctrl+Alt+Mayús+C / Ctrl+Alt+Mayús+R). Con una transacción abierta, junto a ellos se ve «Transacción abierta · N min
  · M sentencias» y en la pestaña «TX N min»: en ámbar pasado el primer umbral y en rojo pasado el segundo (1 y 5
  minutos; en producción, 30 segundos y 2 minutos; se cambian en *Ajustes › Seguridad*). Pasado el rojo, Gib (o un
  aviso si está apagado) te lo recuerda sin quitarte el foco. La barra de estado lista las transacciones abiertas de la
  ventana; un clic lleva a su consola.
- **Nunca se confirma sola**: al cerrar la consola o la ventana, desconectar, eliminar la conexión, cambiar la
  conexión o la base de datos de la consola, volver a *Auto* o salir de Celer con una transacción abierta, Celer
  pregunta **Commit**, **Rollback** o **Cancelar**.
- **Ficheros**: Ctrl+O abre un `.sql`, Ctrl+S lo guarda en su sitio con la misma codificación y saltos de línea, y
  Ctrl+Mayús+S guarda como.
- **Mensajes del servidor** en la pestaña *Salida*: los `NOTICE` de PostgreSQL, los avisos de MySQL y, en SQL Server,
  `PRINT` y `RAISERROR` de gravedad 10 o menor (también `WITH NOWAIT` desde un procedimiento), en orden, como en SSMS.
- **Salida, lo más reciente arriba**: cada ejecución añade su línea arriba del todo, marcada como *última*, y la vista
  vuelve arriba al llegar una nueva. «✦ Corregir con IA» aparece en esa última línea cuando es un error. *copiar*
  copia el SQL de una línea y *copiar todo* la salida entera en el orden en que se ve. Se guardan las 200 últimas.
### Resultados

Los resultados llegan por páginas desde un cursor abierto: aunque la consulta devuelva millones de filas, solo se traen
las que ves. *Cargar todo* lee el resto con progreso y se puede cancelar.

- **Filtro rápido** sobre las filas cargadas.
- **Fijar resultado** (la chincheta) lo conserva al volver a ejecutar: queda en su propia pestaña de resultado, con
  la chincheta, y el nuevo resultado aparece al lado. El botón de comparar de esa pestaña lo enfrenta al resultado
  actual.
- **Comparar con…** (en la barra de resultados o en la paleta) enfrenta el resultado que ves (B) con otro que eliges
  (A): otro resultado o uno fijado de esta consola, de otra consola (también de otra conexión, por ejemplo producción
  frente a preproducción) o las filas cargadas de una tabla abierta.
  - Las filas se emparejan por la **clave primaria** cuando un lado es una tabla (una pestaña de tabla o un
    `SELECT … FROM tabla` sencillo); si no, por una columna única. En *Clave* puedes elegir una o varias columnas, o
    comparar filas enteras.
  - Verás cuántas filas son iguales, cuántas cambian y cuántas están solo en A o solo en B; las celdas cambiadas se
    marcan (al pasar el ratón, su valor en A), las filas que solo están en A aparecen tachadas y las de B al final.
    *Solo diferencias* oculta las iguales e *Intercambiar* cambia A y B.
  - *Exportar* guarda lo que ves en CSV o JSON, con una columna *estado* y, por cada columna con cambios, su valor en A.
  - Los valores se comparan por lo que significan: 12.50 y 12.5, true y 1, o una fecha escrita de dos formas son
    iguales, así que se pueden comparar resultados de dos motores distintos.
  - Se comparan las filas cargadas (hasta 200.000 por lado). Si un lado tiene más, se avisa y se ofrece *Cargar todo*;
    un resultado fijado antes de cargar todas sus páginas se queda con las que tenía.
- **Seleccionar varias filas**: Ctrl+clic (⌘+clic en macOS) en el número de una fila o en cualquiera de sus celdas la
  añade a la selección o la quita, sin tocar las demás: las filas 2, 5 y 9 pueden estar seleccionadas a la vez, aunque
  estén lejos (la 5 y la 5000) y entre medias se carguen más páginas. Mayús+clic selecciona las filas desde la última
  en la que hiciste clic y Ctrl+Mayús+clic añade ese rango a lo que ya había. Un clic normal, una flecha o Esc vuelven
  a la selección de siempre (una celda o un rectángulo).
  - Copiar (Ctrl+C, Ctrl+Mayús+C y todos los formatos de *Copiar como ›*), *Supr* en una tabla y *Exportar selección…*
    toman exactamente esas filas, en el orden de la pantalla. La barra de estado dice cuántas filas hay seleccionadas y
    sus agregados (Σ, media, mínimo, máximo, distintos) son solo de ellas.
  - Ordenar, filtrar o volver a ejecutar quita la selección múltiple, como pasa con la normal.
  - En una columna de clave foránea, Ctrl+clic en el valor sigue abriendo la fila referenciada: para seleccionar esa
    fila, haz Ctrl+clic en su número o en otra de sus celdas.
- **Exportar selección…** (menú de la rejilla) escribe solo las filas y columnas seleccionadas, en CSV, TSV, Excel,
  JSON, SQL, Markdown, HTML o XML, tal como están cargadas en la rejilla (no vuelve a ejecutar la consulta; un binario
  largo sale con su vista previa).
- **Copiar**: el menú de una celda tiene *Copiar* (Ctrl+C), *Copiar con cabeceras* (Ctrl+Mayús+C) y *Copiar como ›*
  (CSV, JSON, Markdown, XML, SQL INSERT, lista IN y WHERE, con los literales del motor de la conexión); **Exportar** a
  disco en streaming. En una tabla, *Filtrar ›* añade el filtro por el valor de la celda (por este valor, excluirlo,
  contiene, es NULL, no es NULL).
- **Mover columnas**: arrastra la cabecera de una columna y la columna entera se levanta (semitransparente, con
  sombra); las demás se apartan para abrirle hueco donde caerá y, cerca del borde, la rejilla se desplaza sola. Al
  soltarla se acomoda en su sitio; Esc durante el arrastre la devuelve a donde estaba. Con *Animaciones: Reducidas*
  las columnas saltan en lugar de deslizarse. Un clic en la cabecera sigue seleccionando la columna y Mayús+clic (o
  Mayús y arrastrar) selecciona varias.
  - Todo sigue el orden de la pantalla: la selección, las flechas y Tab, **Copiar** (con cabeceras y en todos los
    formatos), la búsqueda, el panel de registro y **Exportar**, que escribe las columnas en ese orden aunque vuelva a
    leer la consulta del servidor.
  - *Restablecer orden de columnas*, en el menú de la cabecera, vuelve al orden de la consulta. Un resultado nuevo, o
    volver a ejecutar, empieza también con el orden de la consulta (igual que los anchos).
- El panel derecho muestra el valor completo de una celda (JSON y XML se ven indentados) o la fila como formulario.

## Tablas

Doble clic en una tabla del explorador la abre.

- **Filtros** por columna (igual, contiene, entre, lista de valores, nulos…) o tu propio `WHERE` y `ORDER BY`. Si
  escribes `"texto"` donde querías `'texto'`, Celer lo avisa y lo corrige en un clic.
- **Orden** en el servidor (clic en la cabecera) y **Contar** para el total exacto.
- **Editar**: doble clic o F2 en una celda.
  - Los booleanos se cambian con `t`, `f` o la barra espaciadora.
  - Las fechas tienen un calendario.
  - Las claves foráneas ofrecen las filas de la tabla referenciada, que puedes buscar por nombre.
  - Alt+Insert añade una fila, Supr borra las seleccionadas (también varias sueltas, elegidas con Ctrl+clic: se marcan
    todas y, al guardar, cada una se borra por su clave; Supr sobre filas ya marcadas las restaura) y Ctrl+Mayús+N pone
    NULL.
- **Guardar** (Ctrl+Intro) enseña el SQL antes de ejecutarlo todo en una transacción; si algo falla, no se guarda
  nada. Cada cambio pendiente se puede deshacer por celda o por fila.
- **Claves foráneas**: las columnas FK llevan ↗ en la cabecera. Ctrl+clic en un valor abre la fila referenciada.
- **Columnas**: se mueven arrastrando la cabecera, como en los resultados; la edición, la copia y la exportación siguen
  ese orden.
- **Importar datos** (menú de la tabla o botón de la pestaña): CSV, TSV, JSON o una hoja de Excel / OpenDocument, con
  mapeo de columnas y todo en una transacción.
  - En una hoja, Celer busca la **fila de cabeceras** (salta un título o notas que haya encima); en *Cabeceras* puedes
    elegir otra fila o ninguna. En *Rango* puedes limitar las celdas como en Excel: `B3:F200`, `B3:F` (hasta la
    última fila), `B:F` o vacío para todo.
  - Fechas, números y booleanos se importan **con su tipo** y se convierten al de cada columna: una fecha con hora en
    una columna DATE se queda con la fecha y los decimales no pasan por texto.
  - Un libro grande se lee con progreso y se puede cancelar; las filas se importan por tramos.
  - **Pegar desde Excel**: copia las celdas en Excel y pulsa Ctrl+V en el asistente (o *Pegar celdas copiadas de
    Excel*). Se leen como una hoja: con sus cabeceras, y `1.234,50`, `15/03/2024` o `VERDADERO` como número, fecha y
    booleano.
- **Pegar en la tabla**: Ctrl+V en la rejilla de una tabla pega el bloque copiado desde la celda activa como cambios
  pendientes (las filas que sobran pasan a ser filas nuevas); se guardan con *Guardar*, como cualquier edición.
- **Historial de la fila** (Informix, menú de una fila de la tabla): los cambios de esa fila que quedan en los logs
  lógicos del servidor, del más reciente al más antiguo, con la hora del commit, la transacción (por la posición de su
  commit en el log: los cambios con la misma son de la misma transacción), el usuario y cada columna antes → después.
  *Ver la fila en este momento* enseña la fila entera tras ese cambio y *Todas las columnas* lo hace en todos. Arriba se
  ve qué logs se leyeron y por qué la lectura empieza donde empieza: en el log más antiguo que queda en disco (y solo
  entonces dice «Lo anterior ya no está en los logs»), después de los logs que se llenaron antes de crearse la tabla
  (siguen en disco, pero no tienen cambios suyos) o, tras una recuperación rápida de Informix, después de los que se
  llenaron antes de la hora de creación que esta reescribió. Se lee con la API CDC de Informix, así que:
  - Hace falta la conexión por **JDBC**: por DRDA o por el Client SDK el diálogo dice «No se puede reconstruir» y por
    qué. También hacen falta una base de datos **con log**, una tabla que no sea RAW y con **clave primaria**, la base
    `syscdcv1` (un administrador la crea una vez con `dbaccess - $INFORMIXDIR/etc/syscdcv1.sql`) y un usuario que
    pueda usar la API CDC (el usuario `informix`). Lo que falte se dice como «No se puede reconstruir: …».
  - La API exige *full row logging* en la tabla. Si no lo tiene, Celer lo dice y ofrece **Activar solo durante la
    lectura y leer**: lo desactiva al terminar y lo dice (o avisa si no pudo, con la sentencia para hacerlo a mano). Con
    una conexión de solo lectura no se ofrece. En una tabla con alguna columna de longitud variable (VARCHAR…) los
    cambios anteriores se leen enteros; en una tabla solo con columnas de longitud fija, las modificaciones hechas sin
    *full row logging* no llegan, y el historial sale como **parcial**.
  - El historial sale **parcial**, con el motivo, cuando puede faltar algo: la fila ya existía antes del log más
    antiguo que queda en disco, su clave cambió, el servidor dio un error o se cortó la conexión, se pulsó *Detener*, el
    lector CDC del servidor se quedó parado («no entrega el log N más allá de…», «no respondió…»; un cambio de log
    lógico con `onmode -l` o reiniciar Informix lo recupera; en los minutos después de arrancar Informix, mientras sus
    tareas de arranque escriben en el log, basta con volver a leer más tarde), el último valor leído no es el que
    tiene la fila hoy, o el servidor reescribió la hora de creación de la tabla al recuperarse de una parada brusca
    (un fallo o un proceso matado poco después de crearla): entonces los cambios anteriores a esa hora no se pueden
    atribuir a la tabla con seguridad (podrían ser de una tabla ya borrada) y no se muestran; los posteriores, sí.
    Una lectura cortada nunca dice «sin cambios». Nunca se rellena un valor que el log no tenga.
  - En un resultado de consulta la opción remite a abrir la tabla (un resultado no dice de qué fila sale cada línea).
    En los demás motores aparece desactivada con «No disponible en …».

El menú de una tabla o vista empieza por *Abrir datos* (F4), *Abrir estructura*, *Ver DDL* y el diagrama de
relaciones. **Generar SQL ›** escribe en una consola SELECT, SELECT con los joins de sus claves, SELECT COUNT(*),
INSERT, UPDATE, DELETE, UPSERT/MERGE y DROP (en una vista, los SELECT y el DROP). La pestaña *DDL* tiene *Copiar* y
*Abrir en consola*, que lleva el DDL a una consola nueva de esa conexión y base. *Comparar ›* agrupa marcar la tabla
y comparar sus datos con la marcada.

### Datos de prueba

*Generar datos de prueba…* (menú de la tabla en el explorador o de su pestaña, o «Generar datos de prueba» en la paleta
con la tabla abierta) llena una tabla con datos realistas que cumplen sus restricciones, en todos los motores.

- **Filas** (hasta 1.000.000) y **semilla**: la misma semilla con los mismos ajustes da siempre las mismas filas; el
  dado pone otra. **Datos** en español (nombres, ciudades, teléfonos, NIF…) o en inglés.
- **Un generador por columna**, propuesto por su tipo y su nombre (en español y en inglés: `nombre`, `apellidos`,
  `email`, `telefono`, `direccion`, `ciudad`, `cp`, `pais`, `empresa`, `nif`, `cif`, `iban`, `url`, `usuario`,
  `password`, `descripcion`, `precio`, `cantidad`, `estado`…), que puedes cambiar:
  - por tipo: enteros y decimales en el rango y la escala del tipo (o el que indiques), booleanos, fechas, fechas con
    hora y horas en un rango, UUID, texto dentro de la longitud de la columna, binario (unos bytes al azar), JSON;
  - **Constante**, **Secuencia** (inicio e incremento), **Lista de valores** (uno por línea; `activo *3` sale el
    triple de veces), **Patrón** (`[A-Z]{3}-\d{4}`: clases `[…]`, `\d` dígito, `\l` minúscula, `\u` mayúscula,
    repeticiones `{n}` `{n,m}` `?`, alternativas `(a|b)`), **Expresión** con otras columnas de la misma fila
    (`{nombre|slug}.{apellidos|slug}@example.com`; filtros `lower`, `upper`, `slug`, `initial`; `{#}` es el número de
    fila) y **% de NULL** en las columnas que lo admiten;
  - **No generar**: las columnas de identidad, serial, calculadas o rowversion se dejan al servidor; puedes dejar
    también las que tienen valor por defecto.
- **Restricciones**: NOT NULL, longitudes, precisión y escala; los CHECK sencillos (`IN`, `BETWEEN`, comparaciones) y
  los enum nativos (ENUM/SET de MySQL, tipos enum de PostgreSQL) se convierten en listas y rangos; las columnas únicas
  y la clave primaria reciben valores distintos, también de los que ya hay en la tabla hasta 200.000 filas (con más,
  o en una clave de varias columnas, el diálogo avisa si un valor nuevo podría repetir uno existente; una secuencia
  que empieza tras el máximo o un UUID no avisan); las **claves
  foráneas** toman claves que existen en la tabla referenciada. Si esa tabla está vacía, el diálogo lo dice y ofrece
  *Generar antes datos de …*, que vuelve después a esta tabla. Un CHECK que Celer no sabe leer se avisa.
- **Vista previa**: las 20 primeras filas, y un ejemplo por columna mientras ajustas.
- **Resultado**:
  - *Insertar en la tabla*: por lotes como la importación, en **una sola transacción** y en una sesión propia (la
    transacción que tengas abierta en una consola no se mezcla), con progreso, filas por segundo y **Cancelar**, que
    lo deshace todo. Una conexión de solo lectura no inserta; una de producción pide confirmación.
  - *Script SQL*: los mismos INSERT en una consola nueva sin ejecutar nada (más de 10.000 filas van a un fichero
    `.sql`).
  - *CSV* o *JSON*: las mismas filas a un fichero, sin tocar la base de datos.
- Informix no admite valores literales en columnas BYTE, TEXT, BLOB o CLOB: se quedan en NULL (o con su valor por
  defecto).

## Entender una base de datos

- **Plan de ejecución** (Ctrl+Mayús+E): un árbol con lo que hará el motor, filas estimadas y coste. *Plan real*
  ejecuta la consulta y mide filas y tiempos reales (PostgreSQL y MariaDB). Los avisos señalan recorridos completos
  de tablas grandes, estimaciones muy desviadas, ordenaciones que van a disco o índices que sugiere SQL Server.
- **Diagrama entidad-relación** (menú de un esquema): las tablas ordenadas por dependencias y sus relaciones. Pasa
  el ratón por una tabla para ver las suyas, busca por nombre, doble clic para abrirla (el diagrama se cierra; si
  está en su propia ventana, la tabla se abre en su ventana de Celer, que pasa al frente), y exporta a SVG.
- **Diagrama de relaciones de una tabla** (menú de la tabla, botón *Diagrama de relaciones* en su pestaña *Claves*, o
  la paleta): la tabla y las que enlazan sus claves foráneas, en los dos sentidos (a las que apunta y las que apuntan
  a ella). *Ampliar un nivel* añade las relacionadas con todas las que se ven; el **+N** de una tabla añade solo las
  suyas; el botón de mira que aparece al pasar el ratón por una tabla centra el diagrama en ella (también en el de un
  esquema entero), y *Todo el esquema* vuelve a verlas todas. Para saber qué tablas apuntan a la tuya, Celer lee las
  claves foráneas de todo el esquema en una sola consulta al catálogo, y las columnas solo de las tablas que se ven:
  también en esquemas de miles de tablas se abre al momento. En una conexión ODBC genérica el diagrama abarca todas
  las tablas de la fuente (su carpeta *Tablas*), y sus claves salen de `SQLForeignKeys`.
- **Comparar esquemas**: en el menú de un esquema, *Marcar para comparar*; después, en el de otro (de la misma
  conexión o de otra), *Comparar con…*. Verás las tablas que solo están en un lado y las columnas con otro tipo o
  nulabilidad. *Script para igualar el destino* abre en una consola del destino el SQL que lo dejaría como el origen,
  para revisarlo antes de ejecutarlo; lo que borraría datos queda comentado.
- **Comparar datos** de dos tablas: *Comparar › Marcar para comparar datos* en el menú de una tabla y *Comparar ›
  Comparar datos con…* en el de la otra. Las filas se emparejan por la clave primaria; se marcan las celdas
  cambiadas (al pasar el ratón se ve el valor del destino), las filas que solo están en una y las nuevas. El script para igualar el destino lleva INSERT y
  UPDATE; los DELETE van comentados. Se comparan hasta 50.000 filas por tabla.
- **Actividad del servidor** (menú de la conexión): sesiones y consultas en curso, con cancelar y matar.

## Biblioteca de scripts

Las consultas que repites, guardadas con nombre en la carpeta de datos de Celer (`library.json`). Se abre con
**Alt+8**, con el botón del libro en la barra lateral o en la pestaña *Biblioteca* del panel derecho.

- **Guardar**: **Ctrl+Alt+B** guarda la consola con un nombre y una carpeta. En una consola abierta desde la
  biblioteca, el mismo atajo (o el botón del marcador en la barra de la consola) guarda sus cambios; un punto naranja
  avisa de que hay cambios sin guardar. *Guardar la consola en la biblioteca como script nuevo* crea otro.
- **Buscar**: el cuadro busca en el nombre, la descripción, la carpeta, las etiquetas y el SQL; `#etiqueta` filtra por
  etiqueta (o haz clic en ella). Los scripts también salen en la paleta (**Shift Shift**), cada uno también con su
  *Ejecutar en…*.
- **Favoritos y recientes**: la estrella (o *Añadir a favoritos* en el menú) lo pone en *Favoritos*, arriba del todo;
  debajo, *Recientes* con los cinco últimos que abriste o ejecutaste. Siguen también en su carpeta.
- **Abrir y ejecutar**: clic o **Intro** abre el script en su consola (si ya está abierta, va a ella);
  **Ctrl+Intro** o el botón ▶ lo abre y lo ejecuta entero: en un script de varias sentencias el menú lo dice
  (*Abrir y ejecutar todo (3 sentencias)*). Para ejecutar solo una, ábrelo y pulsa **Ctrl+Intro** en ella. Arrastrado
  al editor, pega su SQL donde lo sueltes.
- **Ejecutar en…** (**Mayús+Intro**, el botón ⏵ en círculo, el menú o la paleta): elige dónde ejecutarlo, sin tocar la
  conexión con la que se guardó. Cada destino es una conexión y, si el motor las tiene, una base de datos (en MySQL y
  MariaDB, el esquema) y en PostgreSQL un esquema, que se pone primero en el `search_path` de esa consola. *Añadir
  destino* lo ejecuta en varios a la vez: una consola por destino, cada una con sus resultados en su pestaña, una
  después de otra. Las confirmaciones de producción y de DELETE/UPDATE sin WHERE se piden en cada destino, y los
  parámetros una sola vez. Si la base de datos elegida no se puede abrir, en ese destino no se ejecuta nada. *Solo
  abrir* abre las consolas sin ejecutar, para elegir la sentencia. La próxima vez se proponen los mismos destinos.
- **Detalles** (lápiz o **Alt+Intro**): una **descripción** (sale bajo el nombre y en la ventana de *Ejecutar en…*), el
  **motor** para el que está escrito (o *Genérico / SQL estándar*) y los **parámetros** del SQL (`:nombre`, `?`,
  `${nombre}`) con un valor por defecto y una descripción: al ejecutar, la ventana de parámetros sale rellena con ese
  valor (o el último que escribiste en esa consola) y explica cada uno.
- **Organizar**: carpetas y subcarpetas (botón de carpeta nueva o clic derecho), etiquetas y una conexión asociada
  (lápiz o **Alt+Intro**). Arrastra scripts y carpetas para moverlos. El menú **⋯** ordena por nombre o por uso y
  muestra solo los de la conexión activa.
- **Teclado**: flechas para moverse (← → pliegan y despliegan), **F2** renombra, **Ctrl+D** duplica, **Ctrl+C**
  copia el SQL, **Supr** borra y **Mayús+F10** abre el menú.
- **Borrar** no pregunta: el aviso que aparece tiene **Deshacer**. Borrar una carpeta con scripts sí pide
  confirmación (y también se puede deshacer).
- **Importar y exportar**: *Importar ficheros .sql* crea un script por fichero en la carpeta seleccionada. Un script
  se exporta como SQL normal; una carpeta o la biblioteca entera, en un solo `.sql` que sigue ejecutándose como script
  y que, al importarlo, recupera los scripts con sus carpetas, etiquetas, descripción, motor y parámetros (los favoritos y
  los destinos de *Ejecutar en…* son de cada equipo y no se exportan).

La biblioteca de versiones anteriores se lee tal cual: los scripts quedan fuera de carpetas y sin etiquetas, y los
`.sql` exportados antes se importan igual que siempre.

### Variables

Valores que defines una vez y escribes como `${nombre}` en consolas y scripts de la biblioteca (un cliente, un esquema,
una fecha de corte…). Se ven y se editan en la pestaña **Variables** del panel derecho (**Alt+9**):

- **Ámbitos**: de *esta consola*, de su *conexión* o *globales*. Al ejecutar vale el de la consola; si no tiene, el de la
  conexión; si tampoco, el global. Por eso el mismo script, ejecutado en otra conexión (con *Ejecutar en…*), toma los
  valores de esa conexión; *Ejecutar en…* los muestra en cada destino antes de ejecutar.
- **Cómo se escriben**: números y NULL tal cual; TRUE y FALSE como los acepta el motor (TRUE / FALSE en PostgreSQL,
  MySQL, MariaDB y SQLite; 1 / 0 en SQL Server; 't' / 'f' en Informix; por ODBC, como el servidor que hay detrás); el
  resto como texto entre comillas. Marca **SQL** para que vaya tal cual (un nombre de tabla, una lista para `IN`…).
  Dentro de cadenas y comentarios no se sustituye nada. Los valores de los parámetros se escriben igual.
- **Sin valor**: una `${nombre}` que ningún ámbito define se pide al ejecutar, como un parámetro.
- La sintaxis no choca con la de ningún motor (`:nombre`, `?`, `$1`, `@var`).
- El **historial** y el registro del servidor MCP guardan el SQL que se envió, con los valores puestos. Las herramientas
  MCP también sustituyen las variables de la conexión y las globales.
- Al **asistente de IA** se le envían los nombres; los valores, solo si la conexión le permite leer datos (nivel
  *Lectura* o *Lectura y escritura* en *Ajustes › IA*).
- Las de conexión y las globales se guardan en `variables.json` (las comparten todas las ventanas); las de una consola,
  con la consola.

### Motor de cada script, plantilla y consulta

Los scripts de la biblioteca, tus plantillas y las consultas del historial llevan los iconos de los motores para los
que están escritos, o *SQL estándar* si no tienen nada propio de uno:

- Celer lo **detecta** por el dialecto: `TOP`, `GETDATE()`, `[corchetes]` o `@@` son de SQL Server; `ILIKE`, `::tipo`
  o `$$` de PostgreSQL; las comillas invertidas (`` `nombre` ``), `AUTO_INCREMENT` o `SHOW TABLES` de MySQL y MariaDB; `FIRST`,
  `SKIP`, `NVL` o `TODAY` de Informix; `PRAGMA` o `sqlite_master` de SQLite; `LIMIT` vale para PostgreSQL, MySQL y
  SQLite. Si el SQL no tiene nada propio, cuenta la conexión con la que se guardó o se ejecutó (borde discontinuo).
  Lo que hay en comentarios y cadenas no cuenta.
- Puedes **fijarlo** a mano en los detalles del script o de la plantilla, también como *Genérico / SQL estándar*.
- Si no coincide con el motor de la consola activa, la etiqueta se pone en amarillo con *otro motor*. Una conexión
  ODBC genérica puede ser cualquier motor: con ella no se avisa nunca.
- **Filtro** *Solo los compatibles con esta conexión*: en el menú **⋯** de la biblioteca (y en la paleta), con el
  embudo del historial y con la casilla de *Ajustes › Plantillas*.
- **Ejecutar en…** avisa en cada destino de otro motor y, si el script está marcado o escrito para otro, pide
  confirmación antes de ejecutar.

Las funciones que un motor no tiene salen en gris con *No disponible en …* en lugar de fallar al pulsarlas: el plan
de ejecución (no en Informix ni en ODBC genérico), el plan real (solo PostgreSQL y MariaDB), la actividad del servidor
(no en SQLite ni en ODBC genérico) y el diagrama E-R y la comparación de esquemas (no en ODBC genérico). La comparación
de datos y las herramientas MCP funcionan en todos.

## Historial

**Ctrl+Alt+E** abre en el panel derecho todo lo que has ejecutado, con su conexión, cuándo, cuánto tardó y cuántas
filas devolvió (o si dio error). El cuadro de arriba busca en el SQL. Clic pega la consulta en la consola; doble clic
la abre en una consola nueva. La papelera lo vacía. Para guardar SQL con nombre, usa la biblioteca.

## Exportar e importar

- **Exportar** (botón de la rejilla, menú de una tabla o de un objeto): CSV (con el separador que elijas), TSV,
  Excel, JSON, XML, SQL INSERT, Markdown o HTML. Escribe en disco sobre la marcha, con progreso y *Cancelar*; desde
  una tabla respeta sus filtros.
- **Importar** (menú de una tabla): ver *Tablas*.

## Asistente de IA y servidor MCP

El asistente (Ctrl+Alt+I) escribe, explica, corrige y optimiza SQL con Claude usando la estructura de tu base de
datos, nunca tus filas. Necesita una clave de API de Anthropic (*Ajustes › IA y MCP*).

El **servidor MCP** (`celer.exe --mcp`) deja que Claude Desktop, Claude Code y otros clientes MCP usen tus conexiones
con un nivel de permiso por conexión (ninguno, solo estructura, lectura o escritura), límites de filas y de tiempo,
columnas enmascaradas y un registro de auditoría.

**Claude Code dentro de WSL**: en *Ajustes › IA y MCP › Claude Code en WSL* aparecen tus distribuciones. Para cada una
ves si la interoperabilidad con Windows está activa, si Claude Code está instalado y el comando con la ruta de
`celer.exe` tal como la ve la distribución (`/mnt/c/…`). *Registrar en WSL* te enseña ese comando, pide confirmación y
lo ejecuta dentro de la distribución; después Celer comprueba en su `~/.claude.json` que quedó registrado. Si Celer
cambia de carpeta (reinstalado en otra ruta), la distribución aparece como *registrado con otra ruta* con el botón
*Volver a registrar*. Una distribución detenida solo se mira al pulsar *Comprobar* (eso la arranca). Desde WSL se
aplican los mismos permisos, la misma ocultación de columnas y el mismo registro que desde Windows; el registro dice
desde dónde llegó cada llamada (Windows o WSL y la distribución).

Mientras el servidor MCP está activo, la barra de estado muestra **MCP · Windows + WSL (Ubuntu)**: dónde están los
clientes que tienen Celer registrado. Al pasar el ratón ves los clientes y la última llamada; con un clic se abre
**Actividad de la IA** (las últimas llamadas: qué hizo, en qué conexión, cuándo y desde dónde; las rechazadas en rojo)
con un botón a *Ajustes › IA y MCP*. Con MCP desactivado no aparece.

**Controlar la aplicación** (*Ajustes › IA y MCP*, desactivado de serie): la IA puede además ver qué tienes abierto en
Celer, abrirte consolas con SQL escrito por ella, tablas (con filtro y orden), definiciones y diagramas E-R, leer la
biblioteca de scripts y, si lo permites, añadir scripts y ejecutar lo que abre. Cada cosa tiene su interruptor:
*Abrir pestañas*, *Escribir en la biblioteca* y *Ejecutar lo que abre*. Nada se salta el nivel de cada conexión:
para ejecutar una consulta hace falta *Lectura* y para una sentencia que modifica, *Lectura y escritura*; la ocultación
de columnas y el registro se aplican igual, y Celer te sigue pidiendo confirmación en producción o sin WHERE.

Lo que abre la IA se ve: la pestaña lleva la marca ✦ (*Abierto por la IA · hace N min*) y destella un momento, y un
aviso dice *La IA ha abierto «X» en la ventana principal* con el botón **Ir**. La IA nunca te quita el foco: si estás
escribiendo, la pestaña se abre en segundo plano (y un diagrama se te ofrece en el aviso en vez de abrirse); si Celer
está detrás de otra ventana, parpadea su botón en la barra de tareas. Los scripts que añade la IA llevan la misma
marca en la biblioteca. Hace falta tener Celer abierto; si no lo está, la IA recibe un aviso claro.

## Varias ventanas

Celer puede tener varias ventanas, por ejemplo una en cada monitor. Todas comparten las conexiones guardadas, la
biblioteca, los ajustes, el tema, los atajos y a Gib; cada una tiene sus pestañas, su explorador y su panel derecho.

- **Ventana nueva**: **Ctrl+Mayús+N** (o *Nuevo › Nueva ventana*). Se abre conectada a lo mismo que la ventana desde
  la que la abres. El atajo depende de dónde esté el foco: en el explorador crea una carpeta y en la rejilla de una
  tabla pone NULL en la celda; en el resto de Celer (editor, pestañas, paneles) abre la ventana nueva.
- **Sacar una pestaña**: arrástrala fuera de la barra de pestañas. Bajo el puntero va una tarjeta con su título,
  su conexión y sus primeras líneas; fuera de las ventanas de Celer se convierte en el contorno de la ventana nueva,
  de su tamaño y justo donde se abrirá (siempre dentro de la pantalla en la que está el puntero), con *Soltar para
  abrir en una ventana nueva* arriba. Al soltarla, la ventana nueva aparece ahí y crece hasta su sitio; Esc durante el
  arrastre lo cancela y la pestaña se queda donde estaba. También con el botón derecho sobre la pestaña: *Abrir en ventana nueva*. La primera vez que
  tienes dos pestañas, Gib (o un aviso, si está apagado) te lo recuerda.
- **Llevarla a otra ventana**: arrástrala sobre otra ventana de Celer: su barra de pestañas se marca y una línea
  enseña dónde quedará (al final si la sueltas fuera de la barra). También *Mover a la ventana…* en el menú de la
  pestaña o en la paleta.
- **Reordenar**: dentro de su barra, la misma línea marca el hueco donde caerá.
- **La sesión no se toca**: una consola movida sigue con la misma conexión, la transacción abierta, las filas que
  faltaban por cargar y las tablas `#temp`. Mientras ejecuta o carga no se puede mover; espera o detenla.
- **Paneles en su propia ventana**: la biblioteca, el asistente de IA, el plan de ejecución, el diagrama E-R y las
  comparaciones tienen un botón *Abrir en su propia ventana* (y *Abrir el panel en su propia ventana* en la paleta).
  La biblioteca y el asistente trabajan con la consola activa de la última ventana de Celer que usaste. *Acoplar* lo
  devuelve a su sitio.
- **Cerrar**: al cerrar una ventana que no es la última, Celer pregunta qué hacer con las pestañas que perderían
  trabajo (una transacción abierta, cambios en una tabla, una consola sin guardar): moverlas a la ventana principal o
  descartarlas; con transacciones abiertas, *Commit y cerrar* o *Rollback y cerrar*. Cerrar la ventana principal con otras abiertas pregunta si quieres salir de Celer o cerrar solo esa.
  Cerrar la última sale de Celer, como siempre.
- **Al volver**: *Salir de Celer* (paleta) cierra todas las ventanas y la próxima vez se abren como estaban, con sus
  pestañas, en su sitio y en su monitor. Si un monitor ya no está, la ventana aparece en uno que sí. Cerrar las
  ventanas una a una hace que solo vuelva la última.

Gib vive en una sola ventana: la que estás usando.

## Personalizar

*Ajustes* (Ctrl+Alt+S). Arriba a la izquierda, **Buscar un ajuste** encuentra cualquiera por su nombre (sin importar
tildes ni mayúsculas) y lleva hasta él. Cada sección tiene **Restablecer sección**, que deja sus ajustes como venían
(con *Deshacer* en el aviso), y abajo están **Exportar ajustes…** e **Importar ajustes…**: un fichero JSON para llevar
tus ajustes a otro equipo (no incluye favoritas ni recientes, que dependen de las conexiones de cada equipo). Al
importar, lo que Celer no entiende se ignora y se dice cuál.

Las secciones van en cuatro grupos: **General** (Apariencia, Editor de tema, Ventana y pestañas, Avisos), **Editor**
(Editor, Resultados, Ejecución, Historial, Plantillas, Atajos de teclado), **Conexiones** (Seguridad, Drivers) e
**IA y MCP**.

- **Apariencia**: diez temas, los de la comunidad y los tuyos, color de acento, densidad, tamaño de la interfaz, Gib
  y animaciones. Con *Seguir al sistema*, eliges qué tema usar cuando el sistema está en modo claro y cuál en modo oscuro (también temas
  propios). El lápiz de un tema propio lo abre en el editor de tema.
- **Editor de tema**: ver [Editor de tema](#editor-de-tema).
- **Editor**: tamaño y tipo de letra, tabulador (2, 4 u 8; con espacios o tabuladores), ajuste de línea, números de
  línea, autocompletado al escribir y su retardo (Ctrl+Espacio abre la lista siempre), mayúsculas o minúsculas en las
  palabras clave (sugerencias y *Formatear SQL*) y pedir el valor de los parámetros. Se aplica al momento a todas las
  consolas abiertas.
- **Resultados**: filas por página, filas alternas, el texto de NULL, fechas como llegan o día/mes/año, números con
  separador de miles, cuántos caracteres de un valor se dibujan en la celda y qué copia Ctrl+C (texto con tabuladores,
  con cabeceras, CSV, Markdown o JSON). Los formatos solo cambian cómo se ve: al copiar, exportar o editar se usa el
  valor tal como lo da el servidor.
- **Ejecución**: **tiempo máximo de una consulta** (en segundos; 0 es sin límite). Pasado ese tiempo Celer cancela la
  sentencia de la consola igual que el botón Detener, en cualquier motor, y el error lo dice. En SQL Server la
  sentencia se corta y la transacción abierta sigue, como en SSMS; solo si se corta mientras llega un valor muy largo
  la conexión se reabre y la transacción se pierde (el aviso lo dice). Y el modo de transacción
  con el que empiezan las consolas nuevas: automático o manual (Commit / Rollback).
- **Ventana y pestañas**: restaurar o no las pestañas y ventanas de la última sesión al iniciar, y si abrir una tabla
  que ya está abierta va a su pestaña o abre otra.
- **Historial**: cuántas consultas y cuántos días se guardan (al bajarlo se borra en el acto lo que sobra) y *Vaciar
  historial*. El historial ocupa como mucho unos 512 bytes por consulta que se guarda (4 MB como mínimo): si guardas
  consultas muy largas, se conservan algo menos de las que dice el ajuste.
- **Avisos**: cuánto duran los avisos (los de error, el doble) y una **notificación del escritorio** cuando una consulta
  que tarda más de N segundos termina mientras estás en otra ventana.
- **Plantillas**: las tuyas, junto a las de serie.
- **Atajos de teclado**: pulsa **+** junto a una acción y después la combinación. Si ya la usa otra acción, Celer
  ofrece moverla. Con AltGr se siguen escribiendo €, @ o # aunque coincidan con un atajo.
- **Seguridad**: confirmaciones de UPDATE/DELETE sin WHERE y en producción, y los umbrales y el recordatorio de
  las transacciones manuales abiertas.
- **IA y MCP**: modelo y clave del asistente, permisos del servidor MCP por conexión y su registro.
- **Drivers**: qué ha encontrado Celer para Informix (Java, JDBC, IBM CLI) y las descargas.

### Editor de tema

*Ajustes › Editor de tema* (también *Editor de tema* en *Apariencia*, o *Editor de tema…* en la paleta) crea un tema
propio a partir de cualquiera de serie. Mientras lo editas, toda la interfaz lo muestra en vivo; la muestra de la
derecha reúne explorador, pestañas, el editor SQL de verdad (con una consulta que enseña cada tipo de token, la
selección, el cursor, paréntesis emparejados y sin pareja, resultados de búsqueda y un aviso), una tabla de resultados
con todo tipo de celdas, la lista de autocompletado, un diálogo y a Gib.

- **General**: autor y descripción (opcionales; se usan al proponer el tema), el tema base (lo que no cambies se toma
  de él, y decide si es claro u oscuro), la fuente de la interfaz y la del editor (cualquier fuente instalada), el
  radio de las esquinas, la altura de las filas de resultados, las sombras y la velocidad de las animaciones.
- **Estilo**: lo que el tema trae además de colores. Los *cargadores* (Clásicos, Elegantes, Retro de 8 bits,
  Minimalistas, Órbitas o Terminal) y su velocidad; el *fondo de la pantalla de inicio* (el de los cargadores, color
  liso, halo, degradado, aurora, puntos o cuadrícula) y sus *frases* (las de Celer, de caballero, frikis, recreativa,
  de DBA, de cocina, espaciales o ninguna); el *adorno* que recorre las barras de progreso (bigote, cohete, patito,
  marciano, avión de papel, fantasma, caracol, gato, rayo o taza de café) con su color, tamaño y velocidad; el *icono
  de la aplicación* (el de Celer, o la «C» en los colores del logo, del acento o del texto), y lo que el tema pone a
  Gib. Cada opción puede quedarse en «Del tema base». Con *Animaciones: reducidas* el adorno se queda quieto al
  principio de la barra y la pantalla de inicio no se anima.
- **Colores**, por grupos: superficies, texto, bordes, acento, estados, **Sintaxis SQL** (palabras clave, operadores,
  funciones, tipos, cadenas, números, booleanos y NULL, comentarios, identificadores, identificadores entre comillas,
  tablas, parámetros, puntuación, paréntesis y errores; cada uno con **N**egrita, **C**ursiva y **S**ubrayado),
  **Editor** (fondo, texto, margen y números de línea, línea actual, cursor, selección con y sin foco, otras
  apariciones, paréntesis, búsqueda, sentencia actual, subrayado de avisos, plegado y barra de desplazamiento, más el
  tamaño de letra, la altura de línea, el espacio entre letras, el ancho del cursor y las ligaduras),
  **Autocompletado y avisos**, **Tabla de resultados** (fondo, texto, cabecera, líneas, cebra, selección, NULL,
  números, fechas, verdadero/falso, celdas cambiadas, filas nuevas y borradas, coincidencias), explorador, logo y
  efectos y Gib. Cada color se elige con el selector o se escribe (`#1e1f22`, `rgb(0 0 0 / 0.4)`…); la flecha vuelve
  al del tema base.
- **Buscar** encima de los grupos encuentra cualquier color por su nombre o su token (`cursor`, `null`,
  `--grid-date`…). **Copiar de otro tema…** trae los colores del grupo que ves (o de todo el tema desde General) de
  cualquier tema de serie o propio, y **Restablecer el grupo** los devuelve al tema base. **Deshacer** y **Rehacer**
  (también Ctrl+Z y Ctrl+Y) recorren los cambios.
- **Contraste**: cada par de texto y fondo muestra su relación de contraste y avisa de los que no llegan a AA (4,5:1;
  3:1 en texto grande y bordes); el aviso sale también debajo del propio color.
- *Guardar*, *Guardar y usar* y *Descartar cambios*; arriba, el tema que editas, su nombre, tema nuevo, duplicar,
  importar, exportar y borrar. Si sales del editor con cambios sin guardar, Celer pregunta antes.
- **Proponer al proyecto** comprueba el tema (un nombre propio, que cambie algo, valores válidos), lo guarda, te deja
  exportarlo, copia su JSON al portapapeles y abre en GitHub el formulario *Proponer un tema* con el nombre, el autor y
  la descripción ya puestos. Pega el JSON en el campo **Tema (JSON)** y arrastra a **Imágenes** las capturas o
  imágenes que necesite. Si se acepta tras revisarlo, el tema llega a Celer con la siguiente versión.

Un tema exportado es un fichero `.celer-theme.json`: al importarlo en otro equipo se ve igual (lleva su color de
acento). Un fichero que no es un tema de Celer, que está dañado, que hizo una versión más nueva o que trae valores que
un tema no admite (un color que no es un color, una fuente rara, medidas fuera de rango) se rechaza entero con el
motivo, sin aplicar nada. Los temas propios aparecen junto a los de serie, en la paleta (*Tema: …*) y en las ventanas
separadas, y viajan con *Exportar ajustes…*.

### Temas de la comunidad

Los temas marcados **Comunidad** en *Apariencia* (y en la paleta, *Tema: …*) los ha propuesto alguien y vienen con
Celer: se eligen como cualquier otro, también para *Seguir al sistema*, pero no se editan: con uno en uso,
el *Editor de tema* abre una copia como tema propio (su fichero también está en `themes/community/` del repositorio).

Para proponer el tuyo, abre en GitHub el formulario [Proponer un tema](https://github.com/e-omunoz/celer/issues/new?template=theme_submission.yml)
(*Proponer al proyecto* en el editor de tema lo abre ya relleno), pega el fichero que escribe *Exportar* y arrastra las
imágenes que use y una captura. Un bot comprueba el tema al abrir o editar la issue y deja el resultado en un
comentario; cuando un mantenedor lo acepta se abre solo el PR que lo añade, y al fusionarlo el tema llega en la
siguiente versión. Detalles y qué se revisa: [docs/THEMES.md](THEMES.md).

## Si algo falla

### Registro de errores

*Ayuda › Registro de errores* (el botón **?** de la barra de la izquierda, o la paleta) muestra lo que ha fallado en
este equipo: errores de los drivers de cada motor, errores de la interfaz, llamadas al núcleo que fallaron y cierres
inesperados del núcleo, con la hora, la versión, dónde pasó y, si la hay, la pila. **Copiar** lo pone en el
portapapeles, **Abrir carpeta** muestra el fichero, **Reportar…** prepara un reporte con los últimos y **Vaciar** lo
borra.

Antes de guardar cada entrada Celer le quita el texto SQL, los valores entre comillas, las contraseñas, las cadenas de
conexión, los servidores y las IP, y las rutas con tu nombre de usuario. El registro ocupa como mucho medio megabyte
(al llenarse, se aparta el anterior y se empieza otro) y **no se envía a ningún sitio**.

### Reportar un fallo o sugerir una mejora

*Ayuda › Reportar un fallo…* o *Sugerir una mejora…* (también en la paleta, en el icono de la derecha de la barra de
estado y en el aviso que aparece tras un error inesperado) prepara un issue para el GitHub de Celer:

- **Reportar un fallo**: título, qué ha pasado, qué esperabas y los pasos. Celer añade la versión, el sistema, el tema y
  el motor y el driver de la conexión activa (por ejemplo «PostgreSQL · nativo · PostgreSQL 17.2» o «Informix · JDBC»),
  nunca el servidor, el usuario, la base de datos ni tus datos. Puedes adjuntar los últimos errores del registro.
- **Sugerir una mejora**: título, qué te gustaría, para qué y el área.
- **Imágenes**: **Capturar la ventana** hace una captura de Celer en un clic; también puedes pegar (Ctrl+V), arrastrar o
  añadir imágenes. El lápiz de cada una permite rodear con un **rectángulo**, señalar con una **flecha** u **ocultar**
  una zona (la pixela en la propia imagen: lo de debajo no se puede recuperar).

**Revisar y enviar** muestra exactamente lo que se enviará, campo por campo. Nada sale de Celer hasta que pulsas **Abrir
en GitHub**: se abre la página de un issue nuevo con todo relleno y lo creas tú con tu cuenta de GitHub. Las imágenes no
caben en la dirección: Celer las guarda en la carpeta de datos (`reports`), abre esa carpeta y copia la primera al
portapapeles para que la pegues en «Capturas». Las rutas con tu nombre de usuario se quitan de lo que escribes.

**Enviar con tu cuenta de GitHub.** En la revisión, *Enviar con mi cuenta de GitHub* guarda un token de GitHub para que
el issue se cree sin salir de Celer. Crea un token clásico con solo el permiso `public_repo` (el enlace *cómo crearlo*
abre la página de GitHub ya preparada), pégalo y pulsa **Guardar**: se guarda en el almacén de credenciales del sistema,
nunca en un fichero, y no se vuelve a mostrar; **Quitar el token** lo borra. Con el token guardado, el botón principal
es **Enviar a GitHub** (y **Abrir en GitHub** sigue disponible): el issue se crea con el mismo texto y queda en *Mis
reportes* con su enlace. Las etiquetas (fallo o mejora y `status:triage`) solo se aplican si tu cuenta puede clasificar
issues en el repositorio; si no, GitHub las omite y el issue se crea igual. GitHub no permite adjuntar imágenes por esta
vía: Celer las guarda, copia la primera y abre el issue en el navegador para que las añadas en un comentario. Si el envío
falla (token no válido o caducado, sin permiso, límite de GitHub, sin conexión), el mensaje dice qué hacer y el
borrador no se pierde.

Lo que no terminas queda como **borrador** en este equipo. *Mis reportes* lista los borradores y los reportes abiertos
en GitHub; pega el enlace del issue creado para tenerlo a mano.

## Gib

Gib piensa mientras corren las consultas, tiene una idea cuando termina una larga y te da consejos. Cuando no haces
nada un rato se entretiene: bosteza, se va a por un café, programa con su portátil, hace malabares, lee o baila. Si
le persigues con el ratón mientras espera, aparta el cursor como a una mosca.

- **Un consejo**: haz clic en él (o *Gib: un consejo* en la paleta). *Otro consejo* pasa al siguiente; primero salen
  los que no has visto.
- **Por su cuenta**: unos minutos después de empezar y como mucho uno cada 15 minutos, solo cuando haces una pausa,
  nunca con una consulta en marcha ni en una conexión de producción, y solo consejos que no has visto. Se cierra solo,
  al escribir o con *Cerrar*; *No más consejos* los desactiva.
- **Sobre la consulta que acabas de lanzar**: avisa de `= NULL` (que nunca es cierto), de `NOT IN (SELECT …)` con
  nulos y de tablas separadas por comas sin `WHERE`; si la consulta tardó, de `LIKE '%…'`, de funciones sobre columnas
  en el `WHERE`, de `UNION` frente a `UNION ALL` y de `ORDER BY` sin límite. Si repites una consulta, propone guardarla
  en la biblioteca. Cada aviso sale una vez por sesión y los consejos, como mucho dos veces.
- *Gib: volver a contar los consejos desde el principio* (paleta) hace que vuelvan a salir todos.

**Tu Gib** (*Ajustes › Apariencia › Gib*, con una vista previa que reacciona a cada cambio):

- **Nombre**: el que usa en sus mensajes y en la paleta (por defecto, «Gib»).
- **Color** de la corbata y los accesorios: el clásico (corbata negra), el color de acento (y cambia con él) u otro.
- **Accesorios**, uno por cada parte del cuerpo y combinables: *Cabeza* (gorra, gorro de lana, chistera, sombrero
  vaquero, gorro de mago, corona, gorro de fiesta, gorro de cocinero, antenas, cascos), *Ojos* (gafas, gafas de sol,
  monóculo, antifaz, gafas pixeladas, parche pirata), *Cara* (bigote, bigote de manillar, barba, nariz de payaso,
  pipa), *Cuello* (bufanda, pajarita, collar de perlas, medalla, pañuelo, acreditación), *Mano* (taza, varita, llave
  inglesa, lupa, rosa, globo) y *Espalda* (capa, mochila cohete, alas, guitarra). Cada opción es una miniatura de Gib
  con el conjunto completo. En cada parte, *Del tema* lleva lo que pone el tema activo (Gentleman Sexy: chistera,
  bigote y pajarita) y *Ninguno* la deja vacía; lo que elijas manda sobre el tema. *Quitar todo* lo deja sin nada y
  *Todo del tema* vuelve a lo del tema. Los accesorios siguen su cabeza, su brazo y su cuerpo en todas las posturas,
  gestos y entretenimientos; lo de la mano solo se ve de pie (con el portátil tiene las manos en el teclado) y lo
  deja mientras sostiene la taza, el libro o las pelotas.
- **Postura en la barra de estado**: de pie, recién levantado, solo la cabeza o con el portátil. Para sus
  entretenimientos se pone de pie.

El aspecto se aplica a todos los Gib de Celer: la barra de estado, el arranque, los estados vacíos y los diálogos.

**Reacciona a lo que pasa**: celebra una consulta que tardó mucho y salió bien, pone cara de error, se rasca la cabeza
ante un resultado vacío, aplaude una exportación grande, se entristece si se corta la conexión y saluda cuando vuelve,
te da los buenos días con la primera consulta del día, te sugiere un descanso tras dos horas seguidas y comenta el
viernes por la tarde (con cuidado si es producción) y las horas tardías. Solo se entretiene cuando de verdad no haces
nada: nunca mientras escribes, corre una consulta o hay un diálogo, la paleta o un menú abiertos.

**Se deja tocar**: con el cursor encima un rato, cierra los ojos a gusto; un clic le da un toque (salta) y tres
seguidos le enfadan. Sus ojos siguen al cursor. En la barra de estado, un clic sigue siendo un consejo.

**Cuánto se hace notar** (*Ajustes › Apariencia › Gib*): mostrarlo o no (apagado no aparece en ningún sitio), poco,
normal o a menudo (como mucho 3, 8 o 16 mensajes suyos por hora, sin sonido y sin quitarte el foco), y por separado
si reacciona a lo que pasa, si se entretiene, si da consejos por su cuenta, si sus ojos siguen al cursor y dónde
aparece: la barra de estado, los estados vacíos y el asistente de IA, el arranque, y las esperas, la guía y los
diálogos. Los avisos sobre la sentencia que acabas de lanzar no cuentan para ese límite. Con *Animaciones:
reducidas*, o si el sistema lo pide, se queda quieto, como el resto de animaciones de Celer (paneles, pestañas,
diálogos, menús y avisos aparecen y se van con un movimiento corto, que el editor de tema hace más rápido o más
pausado). Cuando la ventana no está en primer plano deja de animarse.

## MongoDB

MongoDB es el primer motor no relacional de Celer. Funciona como los demás (explorador, consola, rejilla, tablas,
exportar e importar, solo lectura, producción, túnel SSH, servidor MCP), pero con documentos en lugar de filas.

- **Conexión**: elige *MongoDB* en el formulario. Puedes pegar una **URI** (`mongodb://usuario@servidor:27017/base?replicaSet=rs0`
  o `mongodb+srv://cluster0.ejemplo.net`), que manda sobre servidor, puerto, TLS y opciones, o rellenar **servidor,
  puerto** (27017), **base**, **usuario** y **contraseña**. El usuario es opcional (un MongoDB sin autenticación);
  sin `authSource` en *Opciones avanzadas › Parámetros extra* se autentica contra `admin`. Si la URI lleva la
  contraseña, el formulario ofrece pasarla a *Contraseña* para que se guarde en el almacén de credenciales. *Cifrado
  SSL/TLS* empieza desactivado; *Obligatorio* lo activa y *Confiar en el certificado* acepta certificados propios. El
  túnel SSH necesita servidor y puerto (no una URI). La migración desde DBeaver y DbVisualizer trae también sus
  conexiones de MongoDB (sin contraseña).
- **Explorador**: bases de datos → *Colecciones* y *Vistas* → campos con sus tipos inferidos de una muestra de 100
  documentos (con el porcentaje de documentos que los tienen) e *Índices*. El menú de una colección: *Abrir
  colección* (F4), *Abrir campos e índices*, *Ver definición*, *Nueva consola con find()*, *Plantillas* (buscar,
  contar, agrupar, `$lookup`, `$unwind`, insertar, modificar o borrar por `_id`, crear índice…), *Contar documentos*,
  *Exportar documentos…*, *Importar documentos…* y *Eliminar colección…* (pide confirmación). No hay generación de
  SQL, diagrama de relaciones, comparación de esquemas ni datos de prueba.
- **Consola**: sentencias al estilo mongosh, una por línea o separadas por `;` (una línea que empieza por `.sort(…)`
  sigue la anterior): `db.clientes.find({ ciudad: "Madrid" }).sort({ alta: -1 }).limit(20)`, `aggregate([...])`,
  `countDocuments`, `distinct`, `insertOne`, `updateMany`, `deleteOne`, `createIndex`, `db.getCollection("con
  espacios")`, `use otra_base`, `show collections`. Los argumentos son literales de objeto o Extended JSON:
  `ObjectId("…")`, `ISODate("…")`, `NumberLong`, `/regex/i`. **Celer nunca ejecuta JavaScript**: variables, funciones
  y `$where` se rechazan. Ctrl+Intro ejecuta la sentencia del cursor; el autocompletado ofrece `db.`, las colecciones,
  sus métodos, los operadores (`$match`, `$group`, `$set`…) y los campos muestreados; las plantillas (`find`, `agg`,
  `upd`…) se escriben con su nombre y Tab. No hay transacciones: la consola no muestra Auto/Manual. En producción
  se pide confirmación antes de `drop`, `dropDatabase`, `dropIndex`, `renameCollection`, un `updateMany`/`deleteMany`
  sin filtro y los comandos que escriben. El asistente de IA escribe sentencias de MongoDB, no SQL.
- **Resultados**: cada documento es una fila y sus campos de primer nivel las columnas (`_id` primero); los
  documentos y arrays anidados se ven como JSON, y el panel *Valor* los muestra formateados. En el panel *Registro*,
  *JSON* enseña el documento entero (los anidados como JSON y los `_id` y fechas en Extended JSON), con su botón de
  copiar; *Copiar como › JSON* de la rejilla también conserva los anidados. Las fechas se muestran en UTC.
- **Abrir colección**: como una tabla, pero el filtro (`find`) y el orden (`sort`) son documentos (`{ estado: "A", total: { $gt: 100 } }`,
  `{ alta: -1 }`); las pestañas son *Datos*, *Campos* (los de una muestra de documentos), *Índices* y *Script*
  (`createCollection`/`createIndex`). Los filtros por columna y el clic en la cabecera también funcionan. Se editan los valores de primer
  nivel, se añaden, clonan y borran documentos, y *Guardar* envía `updateOne`/`insertOne`/`deleteOne` por `_id`. Como no
  hay transacciones, cada cambio se aplica por separado y, si uno falla, el aviso dice cuántos se aplicaron.
- **Importar**: JSON, CSV o Excel a una colección con `insertMany`; las columnas del fichero se asignan a los campos
  que tiene la colección (en una colección vacía, añade antes un documento de ejemplo). Lo importado antes de un
  fallo se queda.
- **Exportar**: en JSON, cada documento sale entero en Extended JSON (anidados, `$oid`, `$date`, `$numberDecimal`),
  así que el fichero se puede volver a importar como documentos; CSV, Excel y los demás formatos salen como la
  rejilla. No hay exportación a sentencias SQL. Los números de tipos mezclados se muestran con el más amplio (int y
  long dan una columna long), y al editar se guardan con ese tipo.

## Drivers de Informix

Informix habla dos protocolos: **SQLI**, el suyo (normalmente el puerto 9088), y **DRDA** (a menudo el 9089), que solo
existe si los DBA lo han activado. En el formulario, *Protocolo*:

| Protocolo | Qué usa | Qué necesitas |
|---|---|---|
| **Automático** (recomendado) | El Client SDK si está instalado; si no, JDBC | Lo de la opción que elija |
| SQLI (JDBC) | El driver JDBC de IBM, como DBeaver | Java 11 o superior y el driver: Celer los busca y, si faltan, los descarga cuando se lo pides |
| SQLI (Client SDK / ODBC) | El driver ODBC del Informix Client SDK | El Client SDK instalado |
| DRDA (IBM CLI) | El IBM Data Server Driver | Un listener DRDA en el servidor; Celer descarga el driver |

Por SQLI, el campo **INFORMIXSERVER** es obligatorio: el nombre del servidor (su DBSERVERNAME o un alias). En DBeaver
aparece en la URL como `informixserver=…`. **Probar conexión** dice por qué vía ha conectado.

### JDBC: Java y el driver

Celer no instala nada en el sistema ni pide permisos de administrador. Busca, por este orden:

- **Java**: la ruta de *Ajustes › Drivers*, `JAVA_HOME`, el Java que trae DBeaver, el `java` del `PATH` y el que haya
  descargado Celer. Vale cualquier Java 11 o superior.
- **Driver JDBC**: la ruta de *Ajustes › Drivers*, el que ya descargó DBeaver y el que haya descargado Celer.

Si falta algo, Celer lo dice y ofrece descargarlo a su carpeta de datos, siempre después de que lo confirmes: el driver
(1,7 MB, de Maven Central) y, solo si no hay ningún Java, Eclipse Temurin JRE 21 (unos 50 MB, de Adoptium). Cada
descarga se comprueba con su firma SHA-256, muestra el progreso y se puede cancelar. Las descargas usan el proxy del
sistema.

En *Ajustes › Drivers* se ve qué ha encontrado, se puede elegir el de DBeaver con **Usar** y **Comprobar** arranca Java
y carga el driver.

Java se arranca una sola vez para todas las conexiones JDBC (mientras escribes la contraseña) y no abre ningún puerto:
habla con Celer por su entrada y salida estándar. Celer pide a Informix bloques de 256 KB (`FET_BUF_SIZE=262144`, lo más
rápido en sus pruebas); si quieres otro valor, ponlo en *Parámetros extra*.

**Detener una consulta** funciona como en los demás motores. Si el servidor no la detiene en 5 segundos (algunos
proxies y cortafuegos se comen el aviso de cancelación de Informix), Celer corta esa conexión y abre otra en la misma
base de datos; si había una transacción abierta, avisa de que sus cambios se han deshecho. Las demás pestañas no se
enteran.

### Client SDK (ODBC)

No hace falta si conectas por JDBC. Si prefieres el driver ODBC:

1. Descárgalo de [Actian ESD](https://esd.actian.com/product/HCL_Informix/14.10/Windows_64-Bit/Client) (pide registrarse) o
   de IBM Fix Central / las descargas de Informix (con IBMid y suscripción). Elige siempre la versión de **64 bits**.
2. En el instalador, marca **ODBC Driver**. La instalación pide permisos de administrador.
3. Compruébalo en `odbcad32` (orígenes de datos ODBC de 64 bits › Controladores): debe aparecer
   **IBM INFORMIX ODBC DRIVER (64-bit)**.
4. Elige el protocolo «Automático» o «SQLI (Client SDK / ODBC)».

### DRDA

Solo funciona si el servidor escucha en DRDA. Si no (error `SQL30081N`), usa «Automático» o «SQLI (JDBC)», o pide a los
DBA un alias `drsoctcp` en `sqlhosts` (por ejemplo `miservidor_dr drsoctcp host 9089`) y su nombre en
`DBSERVERALIASES`. Por DRDA hay que indicar siempre la base de datos.

**Tipos que DRDA cambia.** Por DRDA, el servidor convierte algunos tipos de Informix antes de enviarlos, y los
valores no salen igual que por SQLI (JDBC):

| Columna en Informix | Por DRDA | Por SQLI (JDBC) |
|---|---|---|
| `DECIMAL(p)` sin escala (decimal flotante) | `double`: unas 15 cifras significativas, el resto se redondea sin aviso | Exacto |
| `DECIMAL(p,s)` con escala, `MONEY` | Exacto | Exacto |
| `DATETIME … TO FRACTION(n)` | Siempre 6 decimales (`10:30:15.123000`) | Los `n` de la columna (`10:30:15.123`) |
| `DATETIME HOUR TO MINUTE` | Con segundos (`10:30:00`) | `10:30` |
| `BOOLEAN` | 1 / 0 | true / false |

Si necesitas decimales flotantes exactos, conecta por «SQLI (JDBC)» o da escala a la columna (`DECIMAL(32,9)`).

### Errores frecuentes

| Error | Qué pasa | Qué hacer |
|---|---|---|
| `IM002` | El driver ODBC del Client SDK no está instalado | Protocolo «Automático» o «SQLI (JDBC)», o instalar el Client SDK |
| `CLI0199E` | El driver IBM CLI rechaza la cadena de conexión | Revisa la base de datos y los *Parámetros extra* |
| `SQL30081N` | No hay listener DRDA en ese puerto | SQLI (JDBC), o un alias DRDA |
| -908, -761, -25596 | Servidor, puerto o INFORMIXSERVER incorrectos | SQLI suele ser el 9088; INFORMIXSERVER es el DBSERVERNAME o un alias |
| -23101, -23197 | El locale de la conexión no es el de la base | `DB_LOCALE=es_ES.819` (el de tu base) en *Parámetros extra* |

El locale de cada base se consulta con `SELECT dbs_dbsname, dbs_collate FROM sysmaster:sysdbslocale`. Celer muestra
estas explicaciones (y una guía) en lugar del error del driver.

## Instalar y actualizar

Los ficheros de cada versión tienen siempre el mismo nombre, y
`https://github.com/e-omunoz/celer/releases/latest/download/<fichero>` descarga el de la última:

| Sistema | Fichero |
|---|---|
| Windows | `Celer-Setup-Windows.exe` (instalador, para tu usuario y sin administrador) · `Celer-Portable-Windows.exe` (sin instalar) |
| macOS | `Celer-macOS.dmg` (Apple silicon e Intel) |
| Linux | `Celer-Portable-Linux.AppImage` · `Celer-Linux.deb` · `Celer-Linux.rpm` |

`SHA256SUMS.txt` trae el SHA-256 de todos (ver [SECURITY.md](../SECURITY.md)).

**Carpeta de datos propia.** `Celer-Portable-Windows.exe --data-dir E:\Celer` (o la variable de entorno
`CELER_DATA_DIR`) guarda conexiones, ajustes, historial y biblioteca en esa carpeta en vez de la habitual, por ejemplo
en un USB. Esa copia tiene también su propio perfil del navegador interno (`<carpeta>\webview`), guarda las contraseñas
aparte de las de la copia instalada (si le falta una, usa la de la copia instalada sin cambiarla) y puede abrirse a
la vez que ella.

Celer comprueba al arrancar, y cada pocas horas, si hay una versión nueva (se desactiva en el diálogo de
actualizaciones). Solo avisa: no descarga ni ejecuta nada hasta que pulsas **Actualizar**. Entonces, en una copia
instalada con Celer Setup, descarga `Celer-Setup-Windows.exe` a su carpeta de datos local, comprueba su SHA-256 con el
`SHA256SUMS.txt` de la versión, se cierra (preguntando antes si hay trabajo sin guardar) y lo ejecuta, que actualiza con
las mismas opciones y vuelve a abrir Celer. Con **Al cerrar Celer**, la actualización se instala cuando cierres. La copia
portable, macOS y Linux no ejecutan nada: abren la página de la versión para que descargues el fichero.

Al desinstalar, el propio `uninstall.exe` se queda en la carpeta de Celer, porque Windows no deja borrar un programa
mientras se ejecuta; lo quita la siguiente instalación, o puedes borrarlo a mano.

## Dónde guarda Celer sus datos

| | Windows | macOS | Linux |
|---|---|---|---|
| Ajustes, conexiones, historial, biblioteca | `%APPDATA%\es.celer.app` | `~/Library/Application Support/es.celer.app` | `~/.local/share/es.celer.app` (o `$XDG_DATA_HOME`) |
| Contraseñas | Administrador de credenciales | Llavero | Secret Service (GNOME Keyring, KWallet) |
| Drivers descargados (IBM CLI, JDBC, Java) y el puente JDBC | `…\es.celer.app\drivers` | `…/es.celer.app/drivers` | `…/es.celer.app/drivers` |
| Registro de errores | `…\es.celer.app\logs` | `…/es.celer.app/logs` | `…/es.celer.app/logs` |
| Reportes: borradores (`reports.json`) e imágenes (`reports`) | `…\es.celer.app` | `…/es.celer.app` | `…/es.celer.app` |
| Actualización descargada (Celer Setup) | `%LOCALAPPDATA%\es.celer.app\updates` | — | — |

Si uno de esos ficheros se daña, Celer lo aparta con el sufijo `.unreadable-…` y avisa, en lugar de sobrescribirlo.
