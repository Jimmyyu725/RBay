<p align="center">
  <img src="../assets/mark.svg" width="104" alt="RBay">
</p>

# RBay

[English](README.en.md) · [简体中文](../README.md) · [繁體中文](README.zh-Hant.md) · [日本語](README.ja.md) · [한국어](README.ko.md) · [Deutsch](README.de.md) · **Español** · [Français](README.fr.md) · [Italiano](README.it.md) · [Nederlands](README.nl.md) · [Polski](README.pl.md) · [Português (Brasil)](README.pt-BR.md) · [Русский](README.ru.md)

RBay es una herramienta de monitorización y gestión de NAS escrita en Rust. El cliente nativo para macOS usa GPUI para mostrar en tiempo real el uso de la CPU y la memoria, la actividad de los discos, el tráfico de red y el estado de los contenedores Docker. El agente funciona en Linux y macOS y, por defecto, es de solo lectura. Puedes probar la demo sin conexión, sin cuenta en la nube y sin instalar el agente.

## Tres formas de empezar

### 1. Probar solo la interfaz (demo sin conexión)

Si ya tienes el paquete de la aplicación, haz doble clic en **RBay.app**. Para compilar desde el código fuente en un Mac con Xcode y Rust stable:

```sh
./scripts/build.sh
open dist/RBay.app
```

Por defecto se muestra el host virtual **Atlas**. Las métricas se simulan localmente: la demostración no consulta hosts remotos ni monta recursos compartidos, y al reabrir la aplicación vuelve a iniciarse en modo demo. La compilación apunta a la arquitectura local con firma ad hoc y no está notarizada por Apple.

### 2. Ver datos reales en tu Mac

Desde la raíz del código fuente, ejecuta:

```sh
./scripts/try-local.sh
```

El script compila el cliente y el agente si faltan binarios, genera un token de un solo uso, inicia el agente local y conecta la aplicación. Al cerrar la ventana, el agente temporal finaliza y no se instala ningún servicio del sistema. Si hay conflicto de puerto, ejecuta `RBAY_PORT=18791 ./scripts/try-local.sh`.

### 3. Conectar tu propio NAS (Linux)

1. Asegúrate de que el servidor pueda ejecutar binarios independientes de Linux y cuente con acceso SSH. Una ruta SMB común o el panel web del fabricante no proporcionan métricas directamente. Usa el binario `rbay-agent` para tu arquitectura o compílalo desde la raíz del repositorio:
   ```sh
   cargo build --release --locked --manifest-path agent/Cargo.toml
   ```
2. Genera un token aleatorio (por ejemplo, 48 caracteres alfanuméricos desde un gestor de contraseñas), introdúcelo sin eco en Bash e inicia el agente:
   ```bash
   read -rsp 'RBay token: ' RBAY_TOKEN; echo
   export RBAY_TOKEN
   ./agent/target/release/rbay-agent
   ```
   Si usas un paquete Linux precompilado, entra en la carpeta descomprimida y sustituye la última línea por `./rbay-agent`. Por defecto el agente solo escucha en `127.0.0.1:8791`.
3. En una nueva terminal del Mac, abre un reenvío local de puertos por SSH (reemplaza el usuario y el host) y déjalo abierto:
   ```sh
   ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:8791:127.0.0.1:8791 user@nas.example.org
   ```
4. Abre RBay, haz clic en **Conectar dispositivo → Añadir dispositivo**, mantén el modo `RBay Agent` y la dirección `http://127.0.0.1:8791`, pega el token y pulsa **Verificar y conectar**. Para añadir un segundo servidor, elige un puerto local distinto. También puedes usar la dirección HTTPS de tu propio proxy inverso.

## Idioma de la interfaz

Puedes cambiar el idioma en cualquier momento desde **Idioma** en la barra lateral o desde el menú **Language**. RBay ofrece **Según el sistema** más 13 opciones regionales; la preferencia se aplica al instante y se guarda en ese Mac. Para elegir el idioma solo en una ejecución concreta, pasa `--lang`, por ejemplo:

```sh
dist/RBay.app/Contents/MacOS/RBay --lang es
```

## Vistas y atajos de teclado

| Atajo | Vista | Qué muestra |
| --- | --- | --- |
| ⌘1 | Resumen | CPU, memoria, temperatura y E/S de disco. Haz clic en una tarjeta para ver carga por núcleo e historial de 5 min, 15 min y 1 h |
| ⌘2 | Almacenamiento | Espacio usado en el volumen del sistema y volúmenes montados; el modo Portal compatible puede devolver además pools y datasets |
| ⌘3 | Red | Velocidad actual y totales por hora, día y mes. El agente agrupa en UTC sin separar tráfico interno y externo |
| ⌘4 | Contenedores Docker | Filtrado por estado y vista de imagen al expandir. Requiere definir explícitamente `RBAY_DOCKER=1` en el host; no eleva privilegios |
| ⌘5 | Compartidos | Abre las rutas SMB configuradas directamente en Finder, sin gestionar credenciales ni operaciones de archivo |
| ⌘6 | Servicios | Abre en el navegador tus enlaces HTTPS personalizados y los del directorio HTTPS del mismo origen |
| ⌘7 | Dispositivos y conexión | Añadir, cambiar, editar, eliminar o reconectar dispositivos, o volver a la demo en cualquier momento |

Atajos adicionales: **⌘R** actualiza manualmente, **⇧⌘P** pausa o reanuda la actualización automática y **⌘W** cierra la aplicación. Los sensores no disponibles muestran `—`. El historial y el tráfico se almacenan en memoria del agente y se reinician al reiniciarlo. Las métricas en vivo se refrescan cada ~2 s y la capacidad puede retrasarse hasta un minuto. Distintos volúmenes pueden compartir el mismo disco físico: no sumes sus valores directamente.

**Consola web, archivos y almacenamiento:** Inicia el agente con `RBAY_WEB=1`, abre `http://127.0.0.1:8791/console/` en el equipo local o por el túnel SSH e introduce el mismo token. El acceso a archivos está desactivado por defecto. Asigna a `RBAY_FILES_ROOT` la ruta absoluta de una carpeta dedicada que ya exista para explorar y descargar archivos en modo de solo lectura. Con `RBAY_FILES_WRITE=1`, quien tenga el token de administrador también podrá subir archivos, crear carpetas, cambiar nombres, enviar elementos a la papelera, restaurarlos y ajustar el umbral de aviso y el espacio libre reservado. Los permisos de Docker se configuran por separado.

**Gestión opcional de contenedores:** Comprueba el contexto de Docker y `DOCKER_HOST`. Inicia el agente con `RBAY_DOCKER=1` y `RBAY_MANAGE=containers`. Cualquiera que tenga el token de administrador podrá iniciar, detener o reiniciar cualquier contenedor gestionable de la lista. Expande una fila para ver las acciones. El cliente pide confirmación antes de detener o reiniciar. El agente impide detener o reiniciar contenedores con `--rm` porque Docker los eliminaría. Quita `RBAY_MANAGE` y reinicia el agente para volver al modo de solo lectura. La demo y el portal siguen siendo de solo lectura.

## Varios pools y RBay OS

Con `RBAY_WEB=1`, usa `RBAY_SITE` en lugar de `RBAY_FILES_ROOT` para indicar la carpeta privada que contiene `pools.json`. Cada pool usa una carpeta existente o un punto de montaje. En Mac, abre **Miembros** o **Recursos de red** desde la vista de archivos compartidos. Los miembros acceden a la consola web con tokens individuales y solo pueden gestionar archivos según los permisos de cada pool. Las reglas de SMB/NFS generan borradores de configuración: revísalos y aplícalos manualmente en el servidor.

Ejecuta `RBay Console.command` en Mac para probar `Team` (lectura y escritura) y `Archive` (solo lectura). Consulta `os/IMAGE.md` para crear imágenes de disco virtual de arranque basadas en Debian 13 para ARM64 y amd64, y `os/INSTALL.md` para la instalación, actualización, reversión y recuperación.

Para un equipo físico, usa la ISO de instalación AMD64 (BIOS/UEFI) o ARM64 (UEFI). Haz una copia de seguridad y confirma manualmente el disco de destino. [ISO · 简体中文](../os/iso/README.md)

## Privacidad, datos y seguridad

- El Mac solo guarda nombre del dispositivo, dirección, modo de conexión, rutas SMB y enlaces de servicios en `~/Library/Application Support/RBay/servers.json`. No pongas credenciales en esos campos. El token de acceso solo vive en memoria durante la sesión y debe volver a introducirse al reiniciar. Eliminar un dispositivo solo cambia la configuración local del Mac.
- Fuera de direcciones de loopback locales, solo se admite HTTPS y el cliente nunca sigue redirecciones. Ejemplos: `smb://nas.local/Shared` y `https://photos.example.org` (varios elementos separados por comas, sin usuario, contraseña, parámetros de consulta ni fragmentos).
- El modo **Portal compatible** está pensado únicamente para servicios HTTPS que implementan el mismo protocolo JSON y restringen el acceso mediante red o proxy inverso; no envía token, separa tráfico de Internet y LAN y usa las etiquetas horarias del portal. Consulta la [guía del agente](../agent/README.md) y el [modelo de datos](../src/model.rs).
- Si hay tiempo de espera agotado, revisa el túnel SSH o la red. Si aparece un aviso de muestra caducada, comprueba el agente y los relojes del sistema en ambos equipos. En modo demo, añade o selecciona un dispositivo antes de diagnosticar un servidor real.

## Desarrollo, verificación y empaquetado local

El cliente Mac y el agente mantienen bloqueos de dependencias independientes. En Linux basta compilar y probar dentro de `agent/`, sin librerías gráficas. En Mac, desde la raíz del repositorio:

```sh
./scripts/check.sh
./scripts/build.sh
./scripts/build-agent.sh
dist/RBay.app/Contents/MacOS/RBay --probe
./scripts/try-local.sh --probe
```

El primer `--probe` valida la demo sin conexión; el segundo levanta un agente local real. Para probar un agente ya activo, exporta `RBAY_TOKEN` y ejecuta el cliente con `--probe --url http://127.0.0.1:8791`. El código de salida es `1` si falla la comprobación y `2` si los argumentos son inválidos.

Para empaquetar localmente desde una copia limpia de Git con Python 3.11+, ejecuta `python3 scripts/package.py`: genera un archivo de código fuente sin historial Git, incluye el paquete de Mac si los binarios están compilados y añade paquetes de Linux si existen compilaciones cruzadas en `dist/rbay-agent-linux-{x86_64,aarch64}`. Recompila todos los binarios desde el mismo commit antes de empaquetar; el script no sube nada a Internet.

El código del proyecto se distribuye bajo la [licencia MIT](../LICENSE); las dependencias de terceros mantienen sus propias licencias.
