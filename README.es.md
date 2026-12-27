# qtask

Un gestor de tareas rápido para quienes viven en la terminal.

[![CI](https://github.com/leofdezzz/qtask/actions/workflows/ci.yml/badge.svg)](https://github.com/leofdezzz/qtask/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/leofdezzz/qtask)](https://github.com/leofdezzz/qtask/releases/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[English](README.md) · **Español**

![Se añade una tarea con un comando, se listan las pendientes y se gestionan en la vista a pantalla completa](assets/demo.gif)

- **Apuntar es rápido.** `qtask add Corregir el login -d fri` y a seguir. Sin comillas.
- **Sabe dónde estás.** Dentro de un repositorio git, las tareas nuevas toman su nombre como
  proyecto.
- **Comandos y vista a pantalla completa.** Completa, edita y filtra mientras escribes con
  `qtask ui`.
- **Tuyo.** Un archivo SQLite local. Sin cuenta, sin sincronización y sin telemetría.
- **Para scripts.** `--json` en todos los comandos que muestran o cambian tareas.
- **Un solo binario**, sin nada más que instalar.

La interfaz del programa está en inglés.

## Instalación

### Binario ya compilado

| Sistema               | `TARGET`                                                       |
| --------------------- | -------------------------------------------------------------- |
| Linux, x86-64         | `x86_64-unknown-linux-musl`                                    |
| Linux, ARM64          | `aarch64-unknown-linux-musl`                                   |
| macOS, Apple silicon  | `aarch64-apple-darwin`                                         |
| macOS, Intel          | `x86_64-apple-darwin`                                          |
| Windows, x86-64       | Descarga el `.zip` de la [última versión][latest]              |

```sh
TARGET=x86_64-unknown-linux-musl
curl -fsSL https://github.com/leofdezzz/qtask/releases/latest/download/qtask-$TARGET.tar.gz | tar xz
mkdir -p ~/.local/bin && mv qtask-$TARGET/qtask ~/.local/bin/
```

Comprueba que `~/.local/bin` está en tu `PATH`. Cada versión incluye un archivo `SHA256SUMS`.

### Desde el código

Con [Rust](https://rustup.rs) 1.89 o posterior y un compilador de C, porque SQLite se compila dentro
del binario:

```sh
cargo install --locked --git https://github.com/leofdezzz/qtask
```

### Autocompletado

```sh
# bash, con el paquete bash-completion instalado
mkdir -p ~/.local/share/bash-completion/completions
qtask completions bash > ~/.local/share/bash-completion/completions/qtask

# zsh, en cualquier carpeta de tu $fpath
qtask completions zsh > ~/.zfunc/_qtask

# fish
qtask completions fish > ~/.config/fish/completions/qtask.fish
```

Se nota al abrir otra terminal. También admite `elvish` y `powershell`.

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

Las tareas salen ordenadas por prioridad y luego por fecha. Las fechas vencidas aparecen en rojo y
las de hoy en amarillo.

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

En un único archivo SQLite:

| Sistema | Ruta                                                                          |
| ------- | ----------------------------------------------------------------------------- |
| Linux   | `~/.local/share/qtask/qtask.db`, o dentro de `$XDG_DATA_HOME` si está definida |
| macOS   | `~/Library/Application Support/qtask/qtask.db`                                |
| Windows | `%APPDATA%\qtask\qtask.db`                                                    |

Para hacer una copia de seguridad, copia ese archivo. Para usar otro, por ejemplo una lista propia
de un repositorio:

```sh
qtask --db ./tareas.db list
export QTASK_DB=~/notas/qtask.db
```

La salida no lleva colores cuando va a un archivo o a otro programa, ni si `NO_COLOR` está definida.

## Contribuir

Los avisos de errores, las ideas y los pull requests son bienvenidos, también en español: mira
[CONTRIBUTING.md](CONTRIBUTING.md). Los cambios entre versiones están en el
[changelog](CHANGELOG.md).

## Licencia

[MIT](LICENSE)

[latest]: https://github.com/leofdezzz/qtask/releases/latest
