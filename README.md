# qtask

Gestor de tareas para la terminal: rápido, local y sin configuración.

```console
$ qtask add Corregir el login con OAuth -p api -P high -d tomorrow
Added #1 Corregir el login con OAuth (api, high, due 2026-12-28)

$ qtask
ID    PRIORITY  DUE         PROJECT  TITLE
4     high      2026-12-20  -        Renovar certificado
1     high      2026-12-28  api      Corregir el login con OAuth
5     medium    2026-12-27  web      Revisar PR de búsqueda
```

- Comandos cortos para apuntar y completar, y una vista a pantalla completa para organizar.
- Proyectos, prioridades, fechas y etiquetas. Dentro de un repositorio git, el proyecto se pone solo.
- Salida JSON para scripts y autocompletado para la shell.

## Instalación

Necesitas [Rust](https://rustup.rs) 1.89 o posterior y un compilador de C (`gcc` o `clang`),
porque SQLite se compila dentro del binario.

Desde la carpeta del proyecto:

```sh
cargo install --path .
```

El binario queda en `~/.cargo/bin`. Si la terminal no encuentra `qtask`, añade esa carpeta al
`PATH` en tu `~/.bashrc` o `~/.zshrc`:

```sh
export PATH="$HOME/.cargo/bin:$PATH"
```

### Autocompletado

```sh
# bash
mkdir -p ~/.local/share/bash-completion/completions
qtask completions bash > ~/.local/share/bash-completion/completions/qtask

# zsh: la carpeta tiene que estar en tu $fpath
qtask completions zsh > ~/.zfunc/_qtask

# fish
qtask completions fish > ~/.config/fish/completions/qtask.fish
```

En bash hace falta el paquete `bash-completion`. El cambio se nota al abrir otra terminal.

## Uso

| Comando                    | Qué hace                                               |
| -------------------------- | ------------------------------------------------------ |
| `qtask`                    | Lista las tareas pendientes                            |
| `qtask ui`                 | Abre la vista a pantalla completa                      |
| `qtask add <título>`       | Crea una tarea                                         |
| `qtask list` (o `ls`)      | Lista tareas, con filtros                              |
| `qtask search <texto>`     | Busca en títulos, proyectos y etiquetas                |
| `qtask done <id>...`       | Marca tareas como completadas                          |
| `qtask reopen <id>...`     | Vuelve a dejarlas pendientes                           |
| `qtask edit <id>`          | Cambia título, proyecto, prioridad, fecha o etiquetas  |
| `qtask rm <id>...`         | Borra tareas definitivamente, sin pedir confirmación   |
| `qtask projects`           | Muestra los proyectos y cuántas tareas tienen          |
| `qtask completions <shell>`| Genera el autocompletado                               |

`qtask help <comando>` muestra todas las opciones.

### Crear

```sh
qtask add Actualizar dependencias
qtask add "Migración de la base de datos" --project api --priority high --due 2027-01-15
qtask add Revisar PR -p web -P low -d fri -t revision,frontend
```

Solo el título es obligatorio. Las comillas hacen falta si contiene caracteres especiales para la
shell, como `'`, `&` o `#`.

- **Prioridad** (`-P`): `low`, `medium` (por defecto) o `high`. También `l`, `m` y `h`.
- **Fecha** (`-d`): `2027-01-15`, `today`, `tomorrow`, un día de la semana (`fri`) o un plazo
  (`+3d`, `+2w`). Un día de la semana es siempre el próximo, nunca hoy.
- **Etiquetas** (`-t`): una o varias separadas por comas, sin espacios.
- **Proyecto** (`-p`): si no lo indicas y estás dentro de un repositorio git, se usa el nombre de
  su carpeta. Con `--no-project` la tarea se queda sin proyecto.

Ojo con las mayúsculas: `-p` es proyecto y `-P` es prioridad.

### Listar y buscar

```sh
qtask list -p api -P high       # los filtros se combinan
qtask list -p .                 # solo el repositorio actual
qtask list -t bug,frontend      # con todas esas etiquetas
qtask list --status done        # pending (por defecto), done o all
qtask search login oauth        # tienen que aparecer todas las palabras
qtask search migracion -p api   # encuentra "Migración"
```

Las tareas salen ordenadas por prioridad y luego por fecha. En color, las vencidas aparecen en rojo
y las de hoy en amarillo.

La búsqueda incluye las tareas completadas, marcadas con `✓`. La búsqueda, los proyectos y las
etiquetas ignoran mayúsculas y acentos.

### Organizar

```sh
qtask done 1 4 7
qtask edit 2 -p web -d +1w
qtask edit 2 --no-due --no-project
qtask edit 2 -t urgente --untag frontend
```

Si das varios ids y alguno no existe, no se modifica ninguna tarea.

### Vista a pantalla completa

`qtask ui` acepta los mismos filtros que `list`; por ejemplo, `qtask ui -p .`.

| Tecla                       | Acción                                            |
| --------------------------- | ------------------------------------------------- |
| `↑` `↓` o `k` `j`           | Moverse; `g` y `G` van al principio y al final    |
| `espacio` o `intro`         | Completar o reabrir                               |
| `a`                         | Añadir                                            |
| `e`                         | Editar                                            |
| `d`                         | Borrar, con confirmación                          |
| `/`                         | Filtrar mientras escribes; `esc` quita el filtro  |
| `tab`                       | Cambiar entre pendientes, todas y completadas     |
| `q`                         | Salir                                             |

Para añadir y editar se escribe la tarea en una línea, igual que con `qtask add`:

```text
Corregir el login #42 -p api -P high -d fri -t bug
```

Los cambios hechos desde otra terminal aparecen solos en un par de segundos.

### Scripts

Con `--json`, los comandos que muestran o cambian tareas devuelven siempre una lista:

```sh
qtask list --json | jq -r '.[] | select(.due != null) | "\(.due) \(.title)"'
id=$(qtask add Desplegar --json | jq '.[0].id')
```

Cada tarea tiene `id`, `title`, `project`, `priority`, `due`, `tags`, `created_at` y
`completed_at`, que es `null` si está pendiente. Los errores van a stderr, con código de salida 1, o
2 si el comando está mal escrito.

## Dónde se guardan los datos

En un único archivo SQLite: `~/.local/share/qtask/qtask.db` en Linux (respeta `XDG_DATA_HOME`) y
`~/Library/Application Support/qtask/qtask.db` en macOS.

Para usar otro archivo, por ejemplo una lista propia de un repositorio:

```sh
qtask --db ./tareas.db list
export QTASK_DB=~/notas/qtask.db
```

La salida no lleva colores cuando se redirige a un archivo o a otro programa, ni cuando `NO_COLOR`
está definida.

## Desarrollo

```sh
cargo test
cargo clippy --all-targets
cargo run -- --db /tmp/prueba.db list   # sin tocar tus tareas reales
```

```text
src/
├── main.rs              Punto de entrada y códigos de salida
├── cli.rs               Comandos, opciones y validación de argumentos
├── commands.rs          Ejecuta cada comando
├── task.rs              Tipos del dominio: Task, Priority, Filter
├── tags.rs              Conjunto de etiquetas de una tarea
├── store/
│   ├── mod.rs           Lectura y escritura en SQLite; el único módulo con SQL
│   └── migrations.rs    Versiones del esquema
├── tui/
│   ├── mod.rs           Bucle de eventos de `qtask ui`
│   ├── app.rs           Estado y qué hace cada tecla
│   ├── view.rs          Dibujo de la pantalla
│   ├── line.rs          Una tarea escrita en una línea
│   └── input.rs         Campo de texto
├── render.rs            Tablas, mensajes y JSON
├── style.rs             Colores compartidos
├── repo.rs              Proyecto según el repositorio git
├── date.rs              Interpreta fechas como "fri" o "+3d"
└── text.rs              Limpieza y comparación de textos
tests/
└── cli.rs               Pruebas de extremo a extremo con el binario real
```

Para cambiar el esquema, añade un paso al final de `MIGRATIONS`. Las bases de datos existentes se
actualizan solas la próxima vez que se ejecuta `qtask`.
