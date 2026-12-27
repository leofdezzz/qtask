<p align="center">
  <a href="https://leofdezzz.github.io/qtask/es/"><img src="docs/images/sync.gif" alt="Al escribir una tarea en el navegador del PC, aparece enseguida en el panel del portátil, y lo mismo pasa con el foco al empezarlo"></a>
</p>

<h1 align="center">qtask</h1>

<p align="center"><b>Dale trabajo a tu portátil viejo.</b><br>Tus tareas, tu foco y tu PC, en la pantalla de al lado.</p>

<p align="center">
  <a href="https://github.com/leofdezzz/qtask/releases/latest"><img src="https://img.shields.io/github/v/release/leofdezzz/qtask?color=ffcf1a&labelColor=17202e" alt="Última versión"></a>
  <a href="https://github.com/leofdezzz/qtask/actions/workflows/ci.yml"><img src="https://github.com/leofdezzz/qtask/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20macOS%20%7C%20Windows-17202e" alt="Linux, macOS y Windows">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licencia-MIT-17202e" alt="Licencia MIT"></a>
  <a href="https://ratatui.rs"><img src="https://img.shields.io/badge/hecho_con-Ratatui-17202e?labelColor=17202e&color=ffcf1a" alt="Hecho con Ratatui"></a>
</p>

<p align="center"><a href="README.md">English</a> | <b>Español</b> | <a href="https://leofdezzz.github.io/qtask/es/">Web</a></p>

qtask convierte un portátil que te sobre en una segunda pantalla con lo que toca, el foco en el que
estás y cómo va tu PC. Escribe una tarea en el navegador del PC en el que trabajas, en el móvil o en
cualquier terminal, y aparece en el portátil. Con un solo equipo funciona igual de bien.

- **Tareas como las dirías.** `Llamar al banco el viernes a las 16:00 @casa`, en español o en inglés.
- **Un monitor del sistema de verdad.** Dice qué va mal, desde cuándo y qué programa tiene la culpa.
- **Todo se puede deshacer**, desde cualquier sitio, hasta cien pasos atrás.
- **Tuyo.** Un archivo en tu disco. Sin cuenta, sin telemetría y sin nada más que instalar.

## Instalar

Linux y macOS:

```sh
curl -fsSL https://leofdezzz.github.io/qtask/install.sh | sh
```

Windows, en PowerShell:

```powershell
irm https://leofdezzz.github.io/qtask/install.ps1 | iex
```

<details>
<summary><b>Homebrew, Scoop, Debian, Fedora, Arch, Alpine, Cargo y descargas directas</b></summary>

| Con                   | Orden                                                                                                              |
| --------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Homebrew              | `brew tap leofdezzz/qtask https://github.com/leofdezzz/qtask`<br>`brew install leofdezzz/qtask/qtask`               |
| Scoop                 | `scoop install https://raw.githubusercontent.com/leofdezzz/qtask/main/bucket/qtask.json`                            |
| Debian, Ubuntu        | `curl -fsSLO https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.deb`<br>`sudo apt install ./qtask-x86_64.deb` |
| Fedora                | `sudo dnf install https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.rpm`                    |
| Arch, Omarchy         | `curl -fsSLO https://github.com/leofdezzz/qtask/releases/latest/download/qtask-x86_64.pkg.tar.zst`<br>`sudo pacman -U ./qtask-x86_64.pkg.tar.zst`              |
| cargo-binstall        | `cargo binstall qtask` |
| Cargo, compilando     | `cargo install --locked qtask` |

En ARM, cambia `x86_64` por `aarch64`. La [última versión][latest] tiene todos los binarios, el `.apk`
para Alpine y un archivo `SHA256SUMS`, que los instaladores comprueban. Para compilar hacen falta
[Rust](https://rustup.rs) 1.95 o posterior y un compilador de C, porque SQLite va dentro del binario.

Los scripts instalan en `~/.local/bin`, o en `%LOCALAPPDATA%\Programs\qtask` en Windows, sin permisos
de administrador. Vuelve a ejecutarlos para actualizar.

</details>

## Prepara la segunda pantalla

1. **En el portátil**, ejecuta `qtask panel` y pulsa <kbd>r</kbd> y después <kbd>Intro</kbd>. Enseña
   una dirección, y un código para la cámara del móvil.
2. **En el PC**, abre esa dirección en el navegador. Eso es todo: para manejar las tareas no hay que
   instalar nada en el PC.
3. **Para ver cómo va el PC**, instala qtask también en él y ejecuta la orden que enseña el panel:

   ```sh
   qtask connect "http://192.168.0.10:7979/#k7p2m9xq" --install
   ```

   Se queda en segundo plano, también al reiniciar. `qtask connect --uninstall` lo quita.

Con un solo equipo, `qtask web` abre la misma página, y `qtask panel` queda igual de bien en una
esquina de la pantalla.

> [!NOTE]
> Si el PC no puede abrir la dirección, el cortafuegos del portátil está cerrado. El panel enseña la
> orden que abre el puerto solo a tu red.

## Qué hace

### Escríbelo como lo dirías

![Añadir una tarea en la terminal: la línea se explica mientras se escribe](docs/images/demo.gif)

Basta una línea, y mientras la escribes se ve cómo se entiende:

| Escribes                                             | Resultado                                            |
| ---------------------------------------------------- | ---------------------------------------------------- |
| `Llamar al banco el viernes a las 16:00 @casa`       | El próximo viernes a las 16:00, en el proyecto `casa` |
| `Pagar el alquiler el 1 de enero cada mes #dinero`   | Vuelve cada mes cuando la completas                  |
| `Arreglar el login ! @web`                           | Urgente. Sin fecha, espera al final                  |
| `Dentista el 14 de enero a las 9:30 !low`            | Sin prisa                                            |
| `"Black Friday" preparar banner mañana`              | Las comillas protegen lo que no es una fecha         |

Las fechas cuentan al principio o al final de la línea, así que `Preparar la reunión del lunes con
Ana` conserva su título. Primero van las atrasadas, luego las de hoy en orden y después el resto. Las
que tienen hora mandan una notificación. Pega una lista y cada línea será una tarea.

### Mira qué va mal, y quién tiene la culpa

![La página del sistema con un aviso en inglés, «Memoria casi llena: 96 %, sobre todo por firefox», y gráficos del procesador, la memoria, la gráfica y la temperatura](docs/images/system.webp)

El procesador y cada uno de sus hilos, la memoria, gráficas NVIDIA y AMD, la temperatura, la red, los
discos y los procesos, durante la última hora y de todos los equipos que conectes. Cuando algo llega
a su límite, lo dice la primera línea: _Memoria casi llena: 96 %, sobre todo por firefox_. Después
queda en la lista de avisos, con sus horas.

### Léelo desde el otro lado de la mesa

![El panel en una terminal, con el reloj en cifras grandes, las tareas por día y la carga del PC](docs/images/panel.webp)

Reloj, tiempo, tareas, foco y una nota. El panel mantiene la pantalla encendida mientras el portátil
está enchufado, y con batería lo deja dormir. Gasta unos 11 MB de memoria y un 1 % de un núcleo.

El foco va por rondas de 25 minutos con descansos de 5, y uno largo cada cuatro. Empiézalo en una
tarea y el cartel de la página se irá llenando a medida que avanza la ronda.

## Órdenes

| Orden                       | Qué hace                                                              |
| --------------------------- | --------------------------------------------------------------------- |
| `qtask`                     | Lista las tareas pendientes                                           |
| `qtask today`               | Solo lo que toca hoy o está atrasado                                  |
| `qtask add <línea>`         | Añade una tarea; con `-`, una por cada línea de la entrada            |
| `qtask done <id>...`        | Completa tareas; `reopen` las recupera                                |
| `qtask edit <id>`           | Cambia título, proyecto, prioridad, fecha, hora, repetición o etiquetas |
| `qtask rm <id>...`          | Borra tareas                                                          |
| `qtask undo`                | Deshace el último cambio, sea cual sea                                |
| `qtask list`, `search`      | Filtra por proyecto, etiqueta, prioridad, estado o texto              |
| `qtask ui`                  | Las tareas a pantalla completa                                        |
| `qtask panel`               | La segunda pantalla                                                   |
| `qtask web`                 | La página en el navegador; `--lan` la abre a la red                   |
| `qtask connect <dirección>` | Envía el estado de este equipo a un panel                             |

`qtask help <orden>` tiene los detalles. Dentro de un repositorio de git, las tareas nuevas toman su
nombre como proyecto. Las órdenes y su ayuda están en inglés; el panel y la página, en español si tu
sistema lo está.

<details>
<summary><b>Teclas de <code>qtask ui</code> y <code>qtask panel</code></b></summary>

| Tecla                     | Acción                                              |
| ------------------------- | --------------------------------------------------- |
| <kbd>a</kbd>, <kbd>e</kbd> | Añadir, editar; <kbd>tab</kbd> completa `@` y `#`  |
| <kbd>espacio</kbd>        | Hecha, o pendiente otra vez                         |
| <kbd>d</kbd>, <kbd>u</kbd> | Borrar, deshacer                                   |
| <kbd>t</kbd>              | Para hoy                                            |
| <kbd>></kbd>, <kbd><</kbd> | Un día después, un día antes                       |
| <kbd>w</kbd>, <kbd>0</kbd> | Una semana después, sin fecha                      |
| <kbd>+</kbd>, <kbd>-</kbd> | Más o menos urgente                                |
| <kbd>/</kbd>, <kbd>p</kbd> | Buscar, solo un proyecto                           |
| <kbd>tab</kbd>            | Pendientes, todas o hechas                          |
| <kbd>f</kbd>              | Panel: foco en la tarea elegida, pausar y seguir    |
| <kbd>F</kbd>, <kbd>S</kbd> | Panel: saltar la fase, parar                       |
| <kbd>1</kbd>, <kbd>2</kbd> | Panel: tu día, el sistema                          |
| <kbd>n</kbd>, <kbd>c</kbd> | Panel: nota, ciudad para el tiempo                 |
| <kbd>r</kbd>, <kbd>z</kbd> | Panel: conectar, pantalla siempre encendida o no   |

En el navegador, <kbd>n</kbd> va a la tarea nueva, <kbd>/</kbd> a la búsqueda y
<kbd>Ctrl</kbd> <kbd>Z</kbd> deshace.

</details>

<details>
<summary><b>Scripts</b></summary>

Con `--json`, todas las órdenes que enseñan o cambian tareas devuelven una lista:

```sh
qtask list --json | jq -r '.[] | select(.due != null) | "\(.due) \(.title)"'
id=$(qtask add Desplegar --json | jq '.[0].id')
grep -h TODO src/*.rs | qtask add - --raw --project api
```

Cada tarea tiene `id`, `title`, `project`, `priority`, `due`, `time`, `repeat`, `tags`, `created_at` y
`completed_at`, que es `null` mientras está pendiente. Los errores van a stderr con código de salida
1, o 2 si la orden está mal escrita. `--raw` toma el título tal cual, sin buscar fechas.

</details>

<details>
<summary><b>Ajustes</b></summary>

Todos son opcionales, en `~/.config/qtask/config.toml`
(`~/Library/Application Support/qtask` en macOS, `%APPDATA%\qtask` en Windows):

```toml
language = "auto"      # o "en", "es"

[focus]                # minutos
work = 25
rest = 5
long_rest = 15

[panel]
keep_awake = true      # pantalla encendida mientras esté enchufado

[web]
enabled = false        # abrir a la red al empezar el panel
port = 7979

[limits]               # desde dónde avisa, en % y °C
cpu = 90
memory = 90
temperature = 90
disk = 92
```

Las tareas están en un solo archivo SQLite: `~/.local/share/qtask/qtask.db`,
`~/Library/Application Support/qtask/qtask.db` o `%APPDATA%\qtask\qtask.db`. Con `--db` y `QTASK_DB`
se usa otro. Cópialo y ya tienes copia de seguridad.

</details>

<details>
<summary><b>Autocompletado de la terminal</b></summary>

Los paquetes y Homebrew ya lo traen. Si no:

```sh
qtask completions bash > ~/.local/share/bash-completion/completions/qtask
qtask completions zsh > ~/.zfunc/_qtask        # cualquier carpeta de tu $fpath
qtask completions fish > ~/.config/fish/completions/qtask.fish
```

</details>

## Privacidad

Nadie cuenta lo que haces. `qtask panel` y `qtask web` solo salen a internet para dos cosas: la
previsión de [Open-Meteo](https://open-meteo.com), si eliges una ciudad, y medir lo que tarda en
abrirse una conexión con un servidor DNS público (`1.1.1.1` o `8.8.8.8`), sin enviarle nada.

La página está cerrada a la red hasta que la abres, y entonces pide la clave de la dirección. Quien
tenga la clave puede leer y cambiar tus tareas. Viaja **sin cifrar**: úsala en casa, no en la red de
una cafetería.

## Lo que todavía no hace

- Las temperaturas dependen de lo que cuente cada sistema. Windows a menudo no dice nada sin permisos
  de administrador.
- Las gráficas NVIDIA se leen en todos los sistemas, y las AMD solo en Linux.
- La pantalla siempre encendida funciona en escritorios Linux con el servicio
  `org.freedesktop.ScreenSaver`, y en macOS.
- Las tareas no se sincronizan entre bases de datos. Hay una, y todos los dispositivos la abren.

## Contribuir

Los avisos, las ideas y los pull requests son bienvenidos: mira [CONTRIBUTING.md](CONTRIBUTING.md).
Lo que cambia en cada versión está en el [changelog](CHANGELOG.md).

Si qtask le ha dado una segunda vida a un portátil tuyo, una estrella ayuda a que otros lo encuentren.

Licencia [MIT](LICENSE). La página usa la tipografía [Barlow](https://github.com/jpt/barlow), con la
[Open Font License](licenses/Barlow-OFL.txt).

[latest]: https://github.com/leofdezzz/qtask/releases/latest
