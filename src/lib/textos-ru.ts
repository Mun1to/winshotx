/**
 * winshotx en ruso (issue #25). La clave es la frase en espannol tal cual esta en el codigo.
 *
 * Como en los otros idiomas, lo que no este aqui sale en espannol, y las pruebas de `i18n`
 * vigilan que no falte ni sobre nada respecto al ingles.
 *
 * Dos cosas del ruso: se trata de «вы» y en minuscula, como hace Windows; y los numeros van
 * detras de la palabra («снимков: 3»), porque la palabra cambia con el numero y un marcador
 * no puede elegir entre tres formas.
 */
export const RU: Record<string, string> = {
  // La cabecera y los apartados
  Capturar: "Снимок",
  Grabar: "Запись",
  "Teclas de Windows": "Клавиши Windows",
  "La app": "Приложение",
  Guardado: "Сохранено",
  Salir: "Выход",
  "Buscar un ajuste": "Поиск настройки",
  "Apartados de los ajustes": "Разделы настроек",
  "Ayuda y winshotx": "Помощь и winshotx",
  "Los atajos y lo que pasa al pulsarlos.": "Горячие клавиши и что происходит при нажатии.",
  "Qué se hace con la foto en cuanto la tienes.": "Что делать со снимком сразу после съёмки.",
  "El atajo, la fluidez, el sonido y la cámara.": "Горячая клавиша, плавность, звук и камера.",
  "Graba siempre en memoria y te quedas con lo último cuando pasa algo.":
    "Постоянно пишет в память, а когда что-то случится, вы сохраняете последние секунды.",
  "Qué teclas del sistema abren winshotx en vez de Windows.":
    "Какие системные клавиши открывают winshotx вместо Windows.",
  "Dónde guarda, cómo se ve y cuándo arranca.": "Куда сохраняет, как выглядит и когда запускается.",
  "La bienvenida, el tour y de dónde sale winshotx.": "Приветствие, обзор настроек и откуда взялся winshotx.",
  "Los atajos": "Горячие клавиши",
  "Al capturar": "Во время съёмки",
  "Sonido y cámara": "Звук и камера",
  "Lo que guarda": "Что сохраняется",
  "Qué hace este ajuste": "Что делает эта настройка",
  "Así va a salir": "Как это будет выглядеть",
  "Escribe lo que buscas: cursor, sonido, carpeta…": "Введите, что ищете: курсор, звук, папка…",
  "Nada con «{consulta}». Prueba con otra palabra.": "По запросу «{consulta}» ничего нет. Попробуйте другое слово.",

  // Capturar
  "Capturar región": "Снять область",
  "Capturar y abrir el editor": "Снять и открыть редактор",
  "La misma captura, pero al soltar el ratón se abre el editor en vez de la barra de siempre. Para la captura que hay que trabajar: señalar algo con una flecha, tapar un dato o recortar antes de mandarla.":
    "Тот же снимок, но когда вы отпускаете мышь, вместо обычной панели открывается редактор. Для снимков, над которыми нужно поработать: указать на что-то стрелкой, закрыть данные или обрезать перед отправкой.",
  "esa combinación está ocupada": "это сочетание уже занято",
  "Esperar antes de capturar": "Задержка перед снимком",
  "3 segundos": "3 секунды",
  "5 segundos": "5 секунд",
  "Ocultar iconos del escritorio": "Скрывать значки рабочего стола",

  "La captura": "Снимок",
  "Este Windows usa la captura antigua": "Эта версия Windows снимает старым способом",
  "Las fotos de ventanas con aceleración pueden salir con trozos en negro":
    "На снимках окон с аппаратным ускорением могут быть чёрные пятна",
  "winshotx hace las fotos con la captura moderna de Windows, que sí ve lo que dibuja la tarjeta gráfica. Esta versión de Windows no la admite, así que van por la de siempre y una ventana acelerada puede salir con trozos en negro. No hay nada que puedas tocar, y las grabaciones no se ven afectadas.":
    "winshotx снимает современным способом Windows, который видит то, что рисует видеокарта. Эта версия Windows его не поддерживает, поэтому снимки делаются по-старому, и в окне с ускорением могут появиться чёрные пятна. Изменить это нельзя, а на записи это не влияет.",
  "Incluir el cursor": "Показывать курсор",
  "Lupa de píxel": "Пиксельная лупа",
  "Al soltar el ratón": "Когда отпускаете мышь",
  "Sale la barra": "Показать панель",
  "Se copia sola": "Сразу копировать",
  "Copiar al guardar": "Копировать при сохранении",
  "Sonido de obturador": "Звук затвора",
  "Un clic de cámara al capturar, como el de una réflex. Sirve para saber que la captura ha salido sin mirar la pantalla. Viene apagado: en una reunión o grabando un tutorial, un sonido que no esperas es peor que ninguno.":
    "Щелчок камеры при съёмке, как у зеркалки. По нему понятно, что снимок сделан, даже если не смотреть на экран. По умолчанию выключен: на встрече или при записи урока неожиданный звук хуже, чем тишина.",

  // Grabar
  "Cómo se graba": "Как идёт запись",
  "Grabar región": "Записать область",
  "Fotogramas por segundo": "Кадров в секунду",
  "Audio del sistema": "Системный звук",
  Velocidad: "Скорость",
  "dura {n} veces menos, y sale sin sonido": "{n}× короче и без звука",
  "dura el doble, y sale sin sonido": "вдвое длиннее и без звука",
  "a otra velocidad el vídeo sale mudo": "на другой скорости видео будет без звука",
  "los trozos acelerados salen sin sonido": "ускоренные части будут без звука",

  "Paso numerado": "Номер шага",

  "Al terminar": "По окончании",
  "Abrir el editor al terminar": "Открывать редактор по окончании",

  // Los ultimos segundos
  "Los últimos segundos": "Последние секунды",
  "Grabar siempre lo último": "Постоянная запись",
  "Cuánto se guarda": "Сколько хранить",
  "Quedarme con lo último": "Сохранить последнее",
  "primero hay que encenderlo aquí arriba": "сначала включите это выше",
  "ahora mismo hay {n} s guardados": "сейчас в памяти {n} с",
  "Qué pantalla": "Какой экран",
  Ratón: "Мышь",
  "{n}, la principal": "{n}, основной",
  "pantalla {n} · {ancho} × {alto} · {ritmo}/s": "экран {n} · {ancho} × {alto} · {ritmo}/с",
  "{ancho} × {alto} · hasta {tamaño} en disco": "{ancho} × {alto} · до {tamaño} на диске",
  Fluidez: "Плавность",
  "la más fluida; gasta más cuanto más se mueve la pantalla":
    "самая плавная; чем больше движения на экране, тем выше расход",
  "gasta poco con la pantalla quieta": "на неподвижном экране почти не тратит ресурсов",
  "Guardar en…": "Сохранить в…",
  "Ctrl+Mayús+S": "Ctrl+Shift+S",
  "Elegir dónde guardar (Ctrl+Mayús+S)": "Выбрать, куда сохранить (Ctrl+Shift+S)",
  "fotogramas por segundo": "кадров в секунду",
  Nativa: "Исходное",

  // Teclas de Windows
  "Impr Pant": "Print Screen",
  "Usar también Impr Pant": "Использовать и Print Screen",
  "cierra sesión para que Windows la suelte": "выйдите из системы, чтобы Windows её освободила",
  "la versión de la Microsoft Store no puede quitársela a Windows":
    "версия из Microsoft Store не может забрать её у Windows",
  "Bajar de winshotx.com": "Скачать с winshotx.com",
  "tampoco desde la Store: hace falta la de winshotx.com":
    "из Store тоже нельзя: нужна версия с winshotx.com",
  "Windows guarda aparte lo que la versión de la Microsoft Store cambia en sus ajustes, y su tecla no se entera. La versión de winshotx.com, o la de winget, sí puede quedársela.":
    "Windows хранит отдельно всё, что версия из Microsoft Store меняет в настройках, и клавиша об этом не узнаёт. Версия с winshotx.com или из winget может её забрать.",
  "Win + Mayús + S": "Win + Shift + S",
  "Quedarme con Win+Mayús+S": "Забрать Win+Shift+S",
  "cuesta Win+S, la búsqueda": "взамен теряется Win+S, поиск",
  "de winshotx, o pulsa Aplicar si Windows la sigue abriendo":
    "теперь у winshotx; если Windows всё ещё её открывает, нажмите «Применить»",
  "el escritorio todavía la tiene": "она всё ещё у рабочего стола",
  "reiniciando el Explorador…": "перезапуск Проводника…",
  Aplicar: "Применить",
  "Un momento…": "Минутку…",
  "Reinicia el Explorador para que Windows suelte la tecla. La barra de tareas parpadea un segundo y no se cierra nada más.":
    "Перезапускает Проводник, чтобы Windows освободила клавишу. Панель задач мигнёт на секунду, больше ничего не закроется.",

  "La Herramienta de Recortes": "Приложение «Ножницы»",
  "Herramienta de Recortes": "Ножницы",
  "vuelve desde la Microsoft Store": "можно вернуть из Microsoft Store",
  "quitándola…": "удаление…",
  "quitada, ya no abre nada": "удалено, больше ничего не открывает",
  "no estaba instalada": "не было установлено",
  "Ver cómo": "Показать",
  Quitar: "Удалить",
  "Sí, quitarla": "Да, удалить",
  Hecho: "Готово",

  // La app
  Archivos: "Файлы",
  "Carpeta de destino": "Папка для сохранения",
  Abrir: "Открыть",
  Cambiar: "Изменить",
  "Caché de grabaciones": "Кэш записей",
  vacía: "пусто",
  "{tam} en {n} {palabra}": "{tam}, {palabra}: {n}",
  sesión: "сессий",
  sesiones: "сессий",
  Vaciar: "Очистить",

  Tema: "Тема",
  Automático: "Авто",
  Claro: "Светлая",
  Oscuro: "Тёмная",
  Idioma: "Язык",
  "el de Windows": "как в Windows",
  Español: "Испанский",
  Inglés: "Английский",

  Actualizaciones: "Обновления",
  "mirando si hay versión nueva…": "проверка обновлений…",
  "No se pudo mirar si hay versión nueva": "Не удалось проверить обновления",
  "estás en la última versión": "у вас последняя версия",
  "la Microsoft Store se encarga de actualizarla": "обновляется через Microsoft Store",
  "actualizado a la {v}": "обновлено до {v}",
  "la {v} ya está disponible": "доступна версия {v}",
  "descargando la {v}… {pct} %": "загрузка {v}… {pct} %",
  "instalada, solo falta reiniciar": "установлено, осталось перезапустить",
  Buscar: "Проверить",
  "Al día": "Обновлено",
  "Actualizar ahora": "Обновить",
  Reiniciar: "Перезапустить",
  Bienvenida: "Приветствие",
  "Ver otra vez": "Показать снова",
  "Tour de los ajustes": "Обзор настроек",
  Empezar: "Начать",
  "Arrancar con Windows": "Запускать вместе с Windows",
  "Ocultar el icono de la bandeja": "Скрывать значок в трее",
  "Para volver aquí, abre winshotx otra vez": "Чтобы вернуться сюда, снова откройте winshotx",
  "Quita el icono de winshotx de al lado del reloj. Las teclas de captura siguen funcionando igual. Para cambiar algo o cerrar winshotx, ábrelo otra vez como siempre: salen estos ajustes, con «Salir» arriba a la derecha.":
    "Убирает значок winshotx возле часов. Клавиши захвата работают как прежде. Чтобы что-то изменить или закрыть winshotx, снова откройте его как обычно: появятся эти настройки, кнопка «Выход» справа вверху.",

  // Las explicaciones largas, las que salen al dejar el ratón sobre el icono
  "winshotx graba la pantalla todo el rato y va tirando lo viejo, así que lo que acaba de pasar sigue estando ahí aunque no le hubieras dado a grabar. Y cuesta: gasta más cuantos más fotogramas y más resolución le pidas, y cuanto más se mueva lo que hay en la pantalla.":
    "winshotx всё время записывает экран и отбрасывает старое, поэтому то, что только что произошло, остаётся доступным, даже если вы не нажимали запись. Это не бесплатно: чем больше кадров, выше разрешение и больше движения на экране, тем выше расход ресурсов.",
  "Congela la pantalla en el momento de pulsarla y te deja recortar encima de esa foto quieta: lo que se mueva debajo ya no te estorba. Windows se reserva algunas combinaciones para él y esas no llegan hasta aquí.":
    "Замораживает экран в момент нажатия и даёт выделить область на неподвижном снимке: то, что движется под ним, уже не мешает. Некоторые сочетания Windows оставляет себе, и сюда они не доходят.",
  "La pantalla se congela justo al pulsar el atajo, así que un menú abierto se cierra antes de que dé tiempo a fotografiarlo. Con 3 o 5 segundos, pulsas primero, abres el menú y la foto se toma sola cuando ya está delante.":
    "Экран замирает ровно в момент нажатия, поэтому открытое меню закрывается раньше, чем его удаётся снять. С задержкой 3 или 5 секунд вы сначала нажимаете клавиши, потом открываете меню, и снимок делается сам, когда оно уже на экране.",
  "Los iconos se esconden solo durante el disparo, no mientras eliges el recorte, y vuelven aunque la captura falle. Sirve para fotografiar el fondo de pantalla o una ventana con el escritorio detrás sin que salgan tus archivos.":
    "Значки скрываются только на момент съёмки, а не пока вы выбираете область, и возвращаются, даже если снимок не удался. Так можно снять обои или окно на фоне рабочего стола, не показывая свои файлы.",
  "Si el puntero del ratón sale dentro de la captura. Para señalar un botón viene bien; para una captura limpia sobra, y hay que acordarse antes de disparar porque después ya no se puede quitar. Solo afecta a las fotos: en las grabaciones el puntero nunca va cocido, se anota por dónde va y el editor lo dibuja al exportar con su misma imagen, del tamaño que quieras.":
    "Попадает ли указатель мыши на снимок. Чтобы показать на кнопку, он полезен, а на чистом снимке лишний, и решать нужно заранее: потом его не убрать. Касается только снимков: в записях указатель не впечатан, сохраняется его путь, и редактор рисует его при экспорте в том же виде и любого размера.",
  "Mientras arrastras, una lupa de 6 aumentos con retícula te enseña el píxel exacto que hay bajo el cursor y su color en hexadecimal. Con la tecla C te llevas ese color al portapapeles sin capturar nada.":
    "Пока вы выделяете, лупа с 6-кратным увеличением и перекрестием показывает точный пиксель под курсором и его цвет в HEX. Клавиша C копирует этот цвет в буфер обмена, ничего не снимая.",
  "Con la barra sales a decidir: copiar, guardar, editar, anclar encima de todo o leer el texto. Sin ella el recorte se va directo al portapapeles y el overlay desaparece, que es un clic menos cuando siempre haces lo mismo.":
    "С панелью вы каждый раз решаете: скопировать, сохранить, изменить, закрепить поверх всех окон или распознать текст. Без неё область сразу попадает в буфер обмена, и всё закрывается: на один щелчок меньше, если вы всегда делаете одно и то же.",
  "Guardar deja el archivo en tu carpeta, y con esto además lo deja pegable. Es para cuando quieres las dos cosas a la vez: el archivo para luego y la imagen para pegarla ahora mismo en un chat.":
    "При сохранении файл попадает в вашу папку, а с этой настройкой его ещё и можно сразу вставить. Для случаев, когда нужно и то и другое: файл на потом и картинка, чтобы вставить в чат прямо сейчас.",
  "Recortas igual que para una captura, pero en vez de una foto sale un vídeo. El mismo atajo lo termina, así que no hace falta ir a buscar ningún botón mientras grabas.":
    "Вы выделяете область так же, как для снимка, но получается видео. Останавливает его то же сочетание клавиш, так что искать кнопку во время записи не нужно.",
  "Cuántas veces por segundo se mira la pantalla. 30 vale para casi todo; 60 es para movimiento rápido y cuesta el doble de disco y de máquina. El editor puede bajarlo después, pero lo que no se grabó no se inventa.":
    "Сколько раз в секунду считывается экран. 30 хватает почти для всего; 60 нужно для быстрого движения и стоит вдвое больше диска и ресурсов. Редактор может потом снизить частоту, но того, что не записано, уже не добавить.",
  "Graba lo que suena por los altavoces, dentro del mismo vídeo: la voz de una llamada, el audio de un vídeo, la alerta de un programa. No graba tu micrófono, eso es la fila de abajo.":
    "Записывает в то же видео всё, что звучит в колонках: голос в звонке, звук ролика, сигнал программы. Микрофон сюда не входит, он в строке ниже.",
  "Tu voz, en su propia pista: en el editor se sube, se baja o se quita sin tocar el sonido del sistema. Es lo que hace falta para explicar algo mientras lo enseñas, y solo se puede decidir antes de grabar.":
    "Ваш голос на отдельной дорожке: в редакторе его можно сделать громче, тише или убрать, не трогая системный звук. Это нужно, чтобы объяснять то, что показываете, и включить его можно только до начала записи.",
  "Cuánto tiempo hacia atrás se puede rescatar. Más segundos es más memoria y más disco dando vueltas, y hasta que no pase ese tiempo desde que lo encendiste, lo que guardes durará menos de lo que pone aquí.":
    "Сколько времени назад можно вернуть. Чем больше секунд, тем больше памяти и диска в работе, а пока с момента включения не прошло столько времени, сохранённое будет короче, чем указано здесь.",
  "El anillo vigila UNA pantalla y no puede cambiar a mitad, porque mudarse se llevaría por delante lo grabado. Al elegir una, su número aparece un par de segundos en esa misma pantalla para que sepas cuál es.":
    "Постоянная запись следит за ОДНИМ экраном и не может сменить его на ходу, иначе уже записанное пропадёт. Когда вы выбираете экран, на нём на пару секунд появляется его номер, чтобы было понятно, какой это.",
  "A qué tamaño se guarda lo que va entrando. Bajarlo de la resolución nativa ocupa mucho menos y se nota poco en pantalla, y aquí abajo tienes lo que puede llegar a ocupar en disco con lo que hayas elegido.":
    "В каком размере хранится запись. Если взять меньше исходного разрешения, места нужно намного меньше, а на экране разница почти не видна. Ниже указано, сколько это может занять на диске при вашем выборе.",
  "Los fotogramas por segundo del anillo. 15 es suficiente para ver qué pasó y es el que menos molesta al ordenador; 60 se ve suave pero escribe cuatro veces más, y esto está corriendo toda la tarde.":
    "Частота кадров постоянной записи. 15 хватает, чтобы увидеть, что произошло, и это меньше всего нагружает компьютер; 60 выглядит плавно, но пишет вчетверо больше, а работает это весь день.",
  "Grabar también el micrófono": "Записывать и микрофон",
  "Tu voz en lo que rescates. Va aparte del micrófono de grabar porque esto está abierto toda la tarde, y si tu micrófono es el de la webcam, abrirlo enciende la cámara aunque no se grabe su imagen.":
    "Ваш голос в том, что вы сохраните. Настраивается отдельно от микрофона для записи, потому что это работает весь день, а если микрофон встроен в веб-камеру, он включает и камеру, даже если изображение не записывается.",
  "La tecla que rescata. Guarda los últimos segundos y te los abre en el editor **sin dejar de grabar**, así que puedes seguir y volver a rescatar dentro de un rato.":
    "Клавиша, которая возвращает последнее. Сохраняет последние секунды и открывает их в редакторе, **не прерывая запись**, так что можно продолжать и позже сохранить ещё раз.",
  "Al parar una grabación, abrirla para recortarla y exportarla. Apagado, el vídeo o el GIF se guarda solo en tu carpeta, entero y tal cual se grabó, y tú sigues a lo tuyo. Lo que rescatas de los últimos segundos abre el editor igualmente: ahí todavía no hay ningún archivo hecho.":
    "После остановки открывать запись, чтобы обрезать и экспортировать. Если выключено, видео или GIF сам сохраняется в вашу папку целиком, как записан, а вы занимаетесь своими делами. Последние секунды всё равно открываются в редакторе: готового файла там ещё нет.",
  "Windows le tiene asignada la Herramienta de Recortes, y esto se la quita para dársela a winshotx. Si la tecla no responde, hay que cerrar sesión una vez para que Windows la suelte del todo.":
    "В Windows на этой клавише стоят «Ножницы», а эта настройка передаёт её winshotx. Если клавиша не отвечает, один раз выйдите из системы, чтобы Windows окончательно её освободила.",
  "La otra tecla de captura de Windows. Cogerla cuesta Win+S, la búsqueda, porque las dos se registran juntas; y si el Explorador sigue abriendo lo suyo, con Aplicar se reinicia y la suelta.":
    "Второе сочетание Windows для снимков. Взамен теряется Win+S, поиск, потому что они регистрируются вместе; а если Проводник продолжает открывать своё, «Применить» перезапустит его, и он освободит сочетание.",
  "Desactivar sus teclas no la calla del todo: sigue saliendo desde el menú de inicio y desde otras teclas. Quitarla es lo único definitivo, y se puede volver a instalar desde la Microsoft Store cuando quieras.":
    "Отключить клавиши недостаточно: «Ножницы» всё равно открываются из меню «Пуск» и другими клавишами. Окончательно помогает только удаление, а вернуть их можно в любой момент из Microsoft Store.",
  "Donde caen las capturas y los vídeos que guardas. El nombre lo pone winshotx con la fecha y la hora, y si ya existiera uno igual no lo pisa nunca.":
    "Сюда попадают сохранённые снимки и видео. Имя winshotx даёт по дате и времени и никогда не перезаписывает существующий файл.",
  "Los fotogramas en crudo de lo que has grabado, que es lo que permite volver a exportar sin perder calidad. Vaciarlo no toca ni una captura guardada: solo tira lo que quedó a medias en el editor.":
    "Исходные кадры записей: благодаря им можно экспортировать снова без потери качества. Очистка не трогает сохранённые снимки, удаляется только то, что осталось незаконченным в редакторе.",
  "Claro, oscuro, o lo que diga Windows y cambiar con él. Es solo el color de estas ventanas; lo que capturas no cambia.":
    "Светлая, тёмная или как в Windows, с автоматической сменой. Это только цвет этих окон, ваши снимки не меняются.",
  "Español, inglés, chino, ruso, o el de Windows si winshotx lo habla. Cambia al momento y no hace falta reiniciar nada.":
    "Испанский, английский, китайский, русский или язык Windows, если winshotx на нём говорит. Меняется сразу, перезапускать ничего не нужно.",
  "Las cuatro pantallas del primer día, otra vez: lo que hace cada tecla y qué elegir. Dura menos de un minuto y no cambia ningún ajuste.":
    "Четыре экрана первого запуска ещё раз: что делает каждая клавиша и что выбрать. Меньше минуты, настройки не меняются.",
  "Recorre esta pantalla parándose en cada bloque y contando para qué sirve. Es la vía rápida para ver lo que hay aquí sin ir abriendo cosas a ver qué pasa.":
    "Проходит по этому окну, останавливаясь на каждом блоке и объясняя, зачем он нужен. Быстрый способ увидеть, что здесь есть, не открывая всё подряд.",
  "winshotx se abre solo al encender el ordenador y se queda en la bandeja, sin ventana. Sin esto hay que abrirlo a mano cada vez, y las teclas de captura no funcionan mientras no esté abierto.":
    "winshotx сам запускается при включении компьютера и остаётся в трее, без окна. Без этого его придётся каждый раз открывать вручную, а пока он закрыт, клавиши съёмки не работают.",
  "winshotx se abre solo al encender el ordenador y se queda esperando, sin ventana. Sin esto hay que abrirlo a mano cada vez, y las teclas de captura no funcionan mientras no esté abierto.":
    "winshotx сам запускается при включении компьютера и ждёт, без окна. Без этого его придётся каждый раз открывать вручную, а пока он закрыт, клавиши съёмки не работают.",

  // Así va a salir: el dibujo de cada apartado de los ajustes
  "**{atajo}** y eliges la zona con el ratón": "**{atajo}**, и вы выделяете область мышью",
  "Cuenta **{n} s** antes de hacer la foto": "Ждёт **{n} с** перед снимком",
  "La foto sale en cuanto sueltas": "Снимок делается, как только вы отпускаете мышь",
  "Los iconos del escritorio **no salen** en la foto": "Значки рабочего стола **не попадают** на снимок",
  "Los iconos del escritorio salen en la foto": "Значки рабочего стола видны на снимке",
  "El cursor **sale** en la foto": "Курсор **виден** на снимке",
  "El cursor **no sale** en la foto": "Курсор **не виден** на снимке",
  "Una lupa al lado del ratón para afinar al píxel": "Лупа рядом с мышью для точности до пикселя",
  "Al soltar, la foto **se copia sola**": "Когда отпускаете, снимок **копируется сам**",
  "Al soltar, sale **la barra** para elegir qué hacer": "Когда отпускаете, появляется **панель** с выбором действия",
  "Al guardarla, también se copia": "При сохранении ещё и копируется",
  "Sin miniatura en la esquina": "Без миниатюры в углу",
  "Se queda una miniatura en la esquina **{n} s**": "Миниатюра остаётся в углу **{n} с**",
  "Se queda una miniatura en la esquina hasta que la cierres": "Миниатюра остаётся в углу, пока вы её не закроете",
  "Sale sobre un fondo **{fondo}**, con sombra y esquinas redondas":
    "На фоне **{fondo}**, с тенью и скруглёнными углами",
  "Sale tal cual, sin fondo": "Как есть, без фона",
  "Suena el obturador": "Со звуком затвора",
  "Sin sonido de obturador": "Без звука затвора",
  "Con el sonido del PC y tu micrófono": "Со звуком компьютера и микрофоном",
  "Con el sonido del PC, sin micrófono": "Со звуком компьютера, без микрофона",
  "Con tu micrófono, sin el sonido del PC": "С микрофоном, без звука компьютера",
  "Sin sonido": "Без звука",
  "**{atajo}** y eliges qué grabar": "**{atajo}**, и вы выбираете, что записать",
  "A **{fps} fps**": "**{fps} кадров/с**",
  "Con tu cámara en una esquina": "С вашей камерой в углу",
  "Sin cámara": "Без камеры",
  "Al terminar, se abre el editor": "По окончании открывается редактор",
  "Al terminar, se guarda sin abrir nada": "По окончании сохраняется, ничего не открывая",
  ahora: "сейчас",
  "hace {n} s": "{n} с назад",
  "**Grabando siempre**, en memoria, sin guardar nada": "**Пишет постоянно**, в память, ничего не сохраняя",
  "**Apagado**: no graba nada hasta que lo enciendas": "**Выключено**: ничего не пишет, пока вы не включите",
  "**{atajo}** y te quedas con los últimos **{n} s**": "**{atajo}**, и сохраняются последние **{n} с**",
  "A tamaño real, a {fps} fps": "В полном размере, {fps} кадров/с",
  "A {alto}p, a {fps} fps": "{alto}p, {fps} кадров/с",
  "Lo que no guardas se borra solo": "Несохранённое удаляется само",
  "Bloq Despl": "Scroll Lock",
  "abre winshotx": "открывает winshotx",
  "abre la captura de Windows": "открывает снимок Windows",
  Mayús: "Shift",
  "abre la Herramienta de Recortes": "открывает «Ножницы»",
  "**Impr Pant** abre winshotx": "**Print Screen** открывает winshotx",
  "**Impr Pant** sigue siendo de Windows": "**Print Screen** остаётся у Windows",
  "**Win + Mayús + S** abre winshotx": "**Win + Shift + S** открывает winshotx",
  "**Win + Mayús + S** sigue siendo de Windows": "**Win + Shift + S** остаётся у Windows",
  "Tus atajos de winshotx funcionan siempre, cojas estas o no":
    "Ваши сочетания winshotx работают всегда, заберёте вы эти или нет",
  "Guarda en **{carpeta}**": "Сохраняет в **{carpeta}**",
  "Claro u oscuro, como Windows": "Светлая или тёмная, как в Windows",
  "Siempre en claro": "Всегда светлая",
  "Siempre en oscuro": "Всегда тёмная",
  "Arranca con Windows, en la bandeja": "Запускается с Windows, в трее",
  "Arranca con Windows, sin icono": "Запускается с Windows, без значка",
  "Sin icono junto al reloj": "Без значка возле часов",
  "No arranca sola con Windows": "Не запускается с Windows",
  "En el idioma de Windows": "На языке Windows",
  "En español": "На русском",

  // El menu de la bandeja
  "Abrir la carpeta": "Открыть папку",
  "Buscar actualizaciones": "Проверить обновления",
  Ajustes: "Настройки",

  // El campo de los atajos
  "Clic para cambiar el atajo": "Щёлкните, чтобы изменить сочетание",
  "Pulsa la combinación · las que Windows se reserva no llegan hasta aquí":
    "Нажмите сочетание · занятые Windows сюда не доходят",
  "Pulsa la combinación · las que el escritorio se reserva no llegan hasta aquí":
    "Нажмите сочетание · занятые рабочим столом сюда не доходят",
  "Pulsa las teclas…": "Нажмите клавиши…",

  // El tour guiado
  "Cerrar el tour": "Закрыть обзор",
  Atrás: "Назад",
  Siguiente: "Далее",
  Listo: "Готово",
  "La tecla que lo empieza todo": "Клавиша, с которой всё начинается",
  "Congela la pantalla para que recortes con calma. Y puedes pedirle que espere 3 o 5 segundos: es la única forma de fotografiar un menú abierto, porque al pulsar el atajo se cierra.":
    "Замораживает экран, чтобы вы спокойно выделили область. Можно задать задержку 3 или 5 секунд: только так получится снять открытое меню, ведь при нажатии клавиш оно закрывается.",
  "Qué pasa al soltar el ratón": "Что происходит, когда вы отпускаете мышь",
  "Con «Se copia sola» la imagen va al portapapeles y se acabó, cero clics. Con «Sale la barra» eliges cada vez entre copiar, guardar, editar o grabar.":
    "С «Сразу копировать» изображение попадает в буфер обмена, и всё, ни одного щелчка. С «Показать панель» вы каждый раз выбираете: скопировать, сохранить, изменить или записать.",
  "Quitarle las teclas a Windows": "Забрать клавиши у Windows",
  "Impr Pant es gratis. Win+Mayús+S cuesta perder Win+S, la búsqueda, y la fila te lo dice antes de que pulses nada.":
    "Print Screen достаётся даром. За Win+Shift+S придётся отдать Win+S, поиск, и строка предупредит об этом до того, как вы что-то нажмёте.",
  "Ya está: así puedes ayudar": "Вот и всё. Как можно помочь",
  "winshotx es gratis, sin cuentas y sin anuncios, y lo hago yo solo. Si te ahorra tiempo, un café es lo que lo mantiene en pie. Y si no, una estrella en GitHub o contar un fallo ayudan igual.":
    "winshotx бесплатный, без учётных записей и рекламы, и делаю его я один. Если он экономит вам время, кофе помогает ему жить. А если нет, звезда на GitHub или сообщение об ошибке помогают не меньше.",
  "Todo está en estos ocho": "Всё находится в этих восьми",
  "Cada icono es un apartado: deja el ratón encima y te dice su nombre. No hay más pantallas ni menús escondidos, y cada apartado cabe entero sin bajar.":
    "Каждый значок это раздел: наведите мышь, и появится его название. Других окон и скрытых меню нет, и каждый раздел помещается целиком без прокрутки.",
  "Este dibujo cambia en cuanto tocas un ajuste, y debajo te lo dice en frases: si apagas la lupa, desaparece de aquí.":
    "Этот рисунок меняется, как только вы трогаете настройку, а под ним то же самое сказано словами: выключите лупу, и она исчезнет отсюда.",
  "Si no sabes dónde está algo": "Если не можете что-то найти",
  "Pulsa aquí o Ctrl + F y escribe lo que buscas, como «cursor» o «sonido»: te lleva a su apartado y te ilumina la fila.":
    "Щёлкните здесь или нажмите Ctrl + F и введите, что ищете, например «курсор» или «звук»: откроется нужный раздел, и строка подсветится.",

  // La bienvenida
  "Tus teclas": "Ваши клавиши",
  "Al soltar": "После выделения",
  "Pasos de la bienvenida": "Шаги приветствия",
  "Lo que vas a ver": "Что вы увидите",
  "winshotx ya está en marcha": "winshotx уже работает",
  "Vive en la bandeja del sistema, junto al reloj. No hay ventana que dejar abierta: se llama con una tecla, hace lo suyo y desaparece.":
    "Он живёт в трее, рядом с часами. Держать окно открытым не нужно: вы вызываете его клавишей, он делает своё дело и исчезает.",
  "Las dos teclas que lo llaman": "Две клавиши, которые его вызывают",
  "Capturar una región": "Снять область",
  "Grabar en GIF o vídeo": "Записать GIF или видео",
  "Haz clic en una y teclea la combinación que prefieras.": "Щёлкните по одной и нажмите удобное вам сочетание.",
  "Pulsas {atajo} y arrastras la zona": "Нажимаете {atajo} и выделяете область",
  "Pulsas {atajo} y eliges qué grabar": "Нажимаете {atajo} и выбираете, что записать",
  "Todo se queda en tu ordenador: sin cuenta, sin nube y sin nada que subir.":
    "Всё остаётся на вашем компьютере: без учётной записи, без облака, ничего не отправляется.",
  "Esta la tiene otra aplicación. Prueba con otra.": "Её занимает другое приложение. Попробуйте другую.",

  "¿Cómo prefieres capturar?": "Как вам удобнее снимать?",
  "Las dos formas usan el mismo atajo y la misma selección. Lo que cambia es lo que pasa al soltar el ratón, y se puede cambiar cuando quieras desde los ajustes.":
    "В обоих случаях одни и те же клавиши и выделение. Разница в том, что происходит, когда вы отпускаете мышь, и это можно в любой момент изменить в настройках.",
  "Con barra": "С панелью",
  "Seleccionas y eliges qué hacer.": "Выделяете и выбираете действие.",
  "Al vuelo": "На лету",
  "Seleccionas y se copia sola.": "Выделяете, и снимок копируется сам.",
  "De esa barra salen el editor, el GIF y el vídeo": "С этой панели открываются редактор, GIF и видео",
  "Para pegar en un chat sin pensar": "Чтобы сразу вставить в чат",
  "Grabar empieza al soltar, en las dos formas": "Запись в обоих случаях начинается, когда вы отпускаете мышь",
  "Cómo va": "Как это работает",
  "Pulsas el atajo": "Нажимаете клавиши",
  "Arrastras la región": "Выделяете область",
  "Copiar, guardar, editar o grabar": "Скопировать, сохранить, изменить или записать",
  "Ya está en el portapapeles": "Уже в буфере обмена",

  "¿Le quitamos la tecla a la Herramienta de Recortes?": "Заберём клавишу у «Ножниц»?",
  "En Windows, la tecla Impr Pant abre la Herramienta de Recortes. Si quieres, winshotx se queda con ella y responde a ese mismo dedo, sin aprender ningún atajo nuevo.":
    "В Windows клавиша Print Screen открывает «Ножницы». Если хотите, winshotx заберёт её себе, и учить новые сочетания не придётся.",
  "Impr Pant abre": "Print Screen открывает",
  "La Herramienta de Recortes se queda con Impr Pant y winshotx se llama con su atajo.":
    "Print Screen остаётся у «Ножниц», а winshotx вызывается своим сочетанием.",
  "Impr Pant no ha caído: hay otro programa que la tiene cogida.":
    "Print Screen забрать не удалось: её держит другая программа.",
  "Si Windows sigue abriendo la Herramienta de Recortes con Impr Pant, cierra sesión y vuelve a entrar.":
    "Если Print Screen по-прежнему открывает «Ножницы», выйдите из системы и войдите снова.",
  "Se queda en Windows: quitársela apaga también Win + S, la búsqueda. Si la quieres, está en Ajustes, en Teclas de Windows.":
    "Остаётся у Windows: вместе с ней отключится и Win + S, поиск. Если она вам нужна, загляните в Настройки, раздел «Клавиши Windows».",
  "La versión de la Microsoft Store no puede quitarle Impr Pant a Windows. Para usarla, instala winshotx desde winshotx.com o con winget.":
    "Версия из Microsoft Store не может забрать Print Screen у Windows. Чтобы её использовать, установите winshotx с winshotx.com или через winget.",
  "Se queda en Windows: la versión de la Microsoft Store tampoco puede quitársela.":
    "Остаётся у Windows: версия из Microsoft Store тоже не может её забрать.",
  "Tus atajos de winshotx funcionan siempre, cojas esta tecla o no":
    "Ваши сочетания winshotx работают всегда, заберёте вы эту клавишу или нет",

  "Listo, ya puedes capturar": "Готово, можно снимать",
  "Esto es lo que queda configurado. Todo se cambia después desde el icono de la bandeja.":
    "Вот что настроено. Всё можно изменить позже через значок в трее.",
  "Esto es lo que queda configurado. Todo se cambia después en los ajustes: salen al abrir winshotx otra vez.":
    "Вот что настроено. Всё можно изменить позже в настройках: они появятся, если снова открыть winshotx.",
  "Para volver a los ajustes, abre winshotx otra vez": "Чтобы вернуться в настройки, снова откройте winshotx",
  "También con Impr Pant": "Также с Print Screen",
  "se copia al portapapeles": "копируется в буфер обмена",
  "sale la barra para elegir": "появляется панель с выбором",
  "se abre en la bandeja, sin ventana": "открывается в трее, без окна",
  "Dónde se queda": "Где он находится",
  "Pulsa el atajo cuando quieras": "Нажмите сочетание, когда захотите",
  "Con el botón derecho en el icono de la bandeja se abren los ajustes":
    "Правый щелчок по значку в трее открывает настройки",
  "Todo listo": "Всё готово",
  Estilo: "Стиль",

  // La barra de captura, la de grabacion y el editor
  "Salir sin capturar": "Выйти без снимка",
  "Salir sin capturar · Esc": "Выйти без снимка · Esc",
  "No se ha podido preparar la captura": "Не удалось подготовить снимок",
  "Cerrar (Esc)": "Закрыть (Esc)",
  "Pulsa Esc y vuelve a capturar.": "Нажмите Esc и сделайте снимок ещё раз.",
  "Preparando la captura… · Esc para salir": "Подготовка снимка… · Esc для выхода",
  "Clic para": "Щелчок, чтобы",
  "o clic para": "или щелчок, чтобы",
  "capturarla entera": "снять целиком",
  "grabarla entera": "записать целиком",
  "grabarla entera en GIF": "записать целиком в GIF",
  "para llevarte las {total} de una vez": "чтобы снять все {total} сразу",
  "la de antes": "прошлая область",
  Copiar: "Копировать",
  Guardar: "Сохранить",
  Editar: "Изменить",
  "Grabar GIF": "Записать GIF",
  "Grabar vídeo": "Записать видео",
  "Procesando…": "Обработка…",
  Descartar: "Отменить запись",
  Cancelar: "Отмена",
  Pausar: "Пауза",
  Reanudar: "Продолжить",
  Espacio: "Пробел",
  "en pausa": "на паузе",
  "Tiempo grabado": "Время записи",
  "GIF animado": "Анимированный GIF",
  "Vídeo MP4": "Видео MP4",
  "Sonido del sistema grabándose": "Системный звук записывается",
  "Micrófono grabándose": "Микрофон записывается",
  "He parado la grabación: el disco se llenaba. Guárdala, y si no cabe, usa «Guardar en…».":
    "Запись остановлена: диск заполнялся. Сохраните её, а если не хватает места, нажмите «Сохранить в…».",
  "Queda poco disco. Si se acaba, la grabación se para sola y se queda guardada":
    "На диске мало места. Если оно закончится, запись остановится сама и сохранится",
  "disco para {n} min": "диска на {n} мин",
  "La caché sin pérdida está ocupando mucho disco: para y exporta":
    "Кэш без потерь занимает много места: остановите и экспортируйте",
  "¿Descartar?": "Удалить?",
  "Otra vez para tirar la grabación": "Ещё раз, чтобы удалить запись",
  Reproducir: "Воспроизвести",
  Parar: "Стоп",
  "Guardando…": "Сохранение…",
  "sin puntero": "без указателя",

  Editor: "Редактор",
  Cerrar: "Закрыть",
  "Preparando la sesión…": "Подготовка сессии…",
  "Sin vista previa": "Нет предпросмотра",
  "Preparando el vídeo…": "Подготовка видео…",
  "Se puede recortar y exportar igual: lo que no va a funcionar es el play":
    "Обрезать и экспортировать можно, не получится только воспроизвести",
  "Este vídeo no se puede reproducir": "Это видео не воспроизводится",
  Inicio: "Начало",
  Fin: "Конец",
  "Quedarse con un trozo de la imagen (C)": "Оставить только часть изображения (C)",
  "Elegir dónde se guarda": "Выбрать, куда сохранить",
  "El archivo": "Файл",
  Formato: "Формат",
  Dimensiones: "Размеры",
  Proporción: "Пропорции",
  Ancho: "Ширина",
  Alto: "Высота",
  "Proporción bloqueada": "Пропорции закреплены",
  "Proporción libre": "Пропорции свободны",
  Calidad: "Качество",
  "Bucle infinito": "Бесконечный повтор",
  "Motor FFmpeg": "Движок FFmpeg",
  "el vídeo de vista previa no se ha podido abrir": "не удалось открыть видео предпросмотра",
  "Exportar a la carpeta elegida (Ctrl+S)": "Экспортировать в выбранную папку (Ctrl+S)",
  "Exportar y copiar al portapapeles (Ctrl+C)": "Экспортировать и скопировать в буфер обмена (Ctrl+C)",
  "abrir carpeta": "открыть папку",

  // El panel de exportar del editor
  "H.264 por hardware": "H.264 на видеокарте",
  "calidad máxima, más lento": "лучшее качество, медленнее",
  "esta grabación se hizo sin audio": "эта запись сделана без звука",

  // Los tres modos de la barra de captura, y el boton de pantalla entera
  Foto: "Фото",
  "Foto del recorte · F": "Снимок области · F",
  Vídeo: "Видео",
  "Grabar el recorte en MP4 · V": "Записать область в MP4 · V",
  "Grabar el recorte en GIF · G": "Записать область в GIF · G",
  "Pantalla entera": "Весь экран",
  "Pantalla entera, de un clic · P": "Весь экран одним щелчком · P",
  "Elegir qué hacer": "Выбирать действие",
  "Al soltar, elegir qué hacer con el recorte · B": "Отпустив мышь, выбрать, что делать с областью · B",
  "Proporción del recorte": "Пропорции области",
  "Proporción del recorte: {cual} · X": "Пропорции области: {cual} · X",
  libre: "свободно",
  "Ajustes de winshotx": "Настройки winshotx",

  // La tira de miniaturas del editor
  "Falta el identificador de sesión": "Не указан идентификатор сессии",

  // Sueltos del panel de exportar
  "Elegir carpeta…": "Выбрать папку…",

  // Sueltos de la bienvenida
  "o prueba": "или попробуйте",

  // La captura anclada
  Anclar: "Закрепить",
  Copiada: "Скопировано",
  Guardada: "Сохранено",
  "Texto copiado": "Текст скопирован",
  "Arrastra para moverla · Esc para cerrarla": "Перетащите, чтобы переместить · Esc, чтобы закрыть",

  // Copiar el texto de una captura
  "Copiar el texto": "Скопировать текст",
  "No he encontrado texto en esa captura.": "На этом снимке нет текста.",
  "Para leer el texto falta Tesseract.": "Для распознавания текста нужен Tesseract.",
  "Tesseract no tiene ningún idioma instalado.": "В Tesseract не установлен ни один язык.",
  "Para leer el texto falta Tesseract. Instala el paquete tesseract de tu distribución.":
    "Для распознавания текста нужен Tesseract. Установите пакет tesseract вашего дистрибутива.",
  "Tesseract no tiene ningún idioma instalado. Instala el de tu idioma con los paquetes de tu distribución.":
    "В Tesseract не установлен ни один язык. Установите нужный из пакетов вашего дистрибутива.",
  "Tesseract ha tardado demasiado en leer la imagen": "Tesseract слишком долго распознавал изображение",
  "No he encontrado texto en esta imagen.": "На этом изображении нет текста.",
  "No he podido abrir esa imagen para leer su texto.": "Не удалось открыть изображение, чтобы распознать текст.",
  "Windows no tiene ningún idioma con lector de texto instalado. Se añade en Configuración → Hora e idioma → Idioma, en «Opciones» de tu idioma.":
    "В Windows не установлен ни один язык с распознаванием текста. Добавьте его: Параметры → Время и язык → Язык и регион, «Параметры языка» для вашего языка.",

  // El color bajo el cursor
  copiado: "скопировано",

  // El zoom que se acerca a los clics
  "Acercarse a los clics": "Приближать к щелчкам",
  "sin zoom": "без приближения",

  // El puntero dibujado, y lo que falta en el sistema para guardar
  "Para guardar en MP4 falta el codificador de vídeo H.264 del sistema.":
    "Чтобы сохранить в MP4, нужен системный видеокодировщик H.264.",
  "Falta un codificador de sonido AAC en el sistema: el MP4 se guardará sin sonido.":
    "В системе нет кодировщика звука AAC: MP4 сохранится без звука.",
  "Se instala con:": "Команда для установки:",
  "Esta AppImage no puede usar los codificadores de tu sistema, y sin ellos no hay MP4. Instala winshotx con el paquete .deb o .rpm.":
    "Этот AppImage не может использовать кодировщики вашей системы, а без них нет MP4. Установите winshotx из пакета .deb или .rpm.",
  "Instala los plugins «bad» de GStreamer de tu distribución.":
    "Установите плагины «bad» для GStreamer из вашего дистрибутива.",
  "Esta grabación ya lleva el cursor de Windows dentro: vas a ver dos.":
    "В этой записи уже есть курсор Windows: вы увидите два.",

  // Al copiar el resultado de exportar
  "Copiado: ya se puede pegar": "Скопировано: можно вставлять",
  "Copiado: el archivo y su ruta": "Скопировано: файл и путь к нему",
  "No se ha podido copiar": "Не удалось скопировать",

  // Recortar la imagen
  Recortar: "Обрезать",
  "Quitar el recorte": "Убрать обрезку",
  "Lo que se va a exportar": "Что будет экспортировано",

  // El marco al exportar
  "Aire alrededor": "Отступы",
  Sombra: "Тень",
  Blanco: "Белый",
  Negro: "Чёрный",
  Gris: "Серый",
  Atardecer: "Закат",
  Menta: "Мята",

  // El microfono
  Micrófono: "Микрофон",

  // Marcar los clics
  "Marcar los clics": "Отмечать щелчки",

  // Ensennar los atajos
  "Enseñar los atajos": "Показывать сочетания клавиш",
  "solo con Ctrl, Alt o Win: lo que escribes no sale": "только с Ctrl, Alt или Win: набранный текст не виден",

  // Anotar sobre la captura
  Flecha: "Стрелка",
  Rectángulo: "Прямоугольник",
  Texto: "Текст",
  Resaltar: "Маркер",
  Mosaico: "Мозаика",
  "Pulsa en la imagen y escribe": "Щёлкните по изображению и пишите",
  "Escribe aquí": "Пишите здесь",
  "Silenciar la vista previa (M)": "Выключить звук предпросмотра (M)",
  "Oír la vista previa (M)": "Включить звук предпросмотра (M)",
  "Volumen de la vista previa": "Громкость предпросмотра",
  "Volumen de la vista previa: {porCiento} % (↑ ↓)": "Громкость предпросмотра: {porCiento} % (↑ ↓)",
  "Deshacer (Ctrl+Z)": "Отменить (Ctrl+Z)",
  "Últimas capturas": "Последние снимки",
  "Copiar {nombre}": "Копировать {nombre}",
  "Copiada: {nombre}": "Скопировано: {nombre}",
  "No he podido copiarla": "Не удалось скопировать",
  "hace un momento": "только что",
  "hace {minutos} min": "{minutos} мин назад",
  "hace {horas} h": "{horas} ч назад",
  "hace {dias} días": "{dias} дн. назад",
  "W: grabar solo esta ventana": "W: записать только это окно",
  "Copiar el texto de la imagen": "Скопировать текст с изображения",
  "Texto copiado: {palabras} palabras": "Текст скопирован, слов: {palabras}",
  "Tapar datos personales": "Скрыть личные данные",
  "No he encontrado datos personales en esta imagen": "На этом изображении нет личных данных",
  "Tapado: {detalle}": "Скрыто: {detalle}",
  "Quitar todas": "Убрать все",

  // Los bloques de «Grabar»
  "El sonido": "Звук",

  // Acerca de, y como se ayuda
  "Acerca de": "О программе",
  "Gratis, sin cuentas y sin anuncios, con licencia MIT. Lo hago yo solo, y ni las capturas ni los vídeos salen nunca de tu ordenador: aquí no hay servidor al que mandarlos.":
    "Бесплатно, без учётных записей и рекламы, лицензия MIT. Делаю его я один, и ни снимки, ни видео никогда не покидают ваш компьютер: сервера, куда их отправлять, просто нет.",
  "La web": "Сайт",
  "Invítame a un café": "Угостить меня кофе",
  "Es la única forma de apoyar winshotx: no hay versión de pago, ni anuncios, ni datos que vender. Se paga una vez, la cantidad la pones tú, y no hace falta cuenta.":
    "Это единственный способ поддержать winshotx: нет ни платной версии, ни рекламы, ни данных на продажу. Платёж разовый, сумму выбираете вы, учётная запись не нужна.",
  Invitar: "Угостить",
  "Llegó casi mudo (la app que sonaba estaba muy baja en el mezclador de Windows) y se subió {n} dB al grabar.":
    "Звук был почти не слышен (громкость приложения сильно убавлена в микшере Windows), при записи он усилен на {n} дБ.",
  "El sonido del PC llegó casi mudo: lo he subido {n} dB":
    "Звук компьютера был почти не слышен: усилен на {n} дБ",
  "No sonó nada en el PC mientras grababas.": "Во время записи на компьютере ничего не звучало.",
  "Se grabó casi sin sonido: la app que sonaba estaba muy baja en el mezclador de Windows.":
    "Запись почти без звука: громкость приложения была сильно убавлена в микшере Windows.",
  "El micrófono no mandó nada: mira que no esté silenciado ni sin permiso en Windows.":
    "Микрофон ничего не передал: проверьте, не выключен ли он и есть ли разрешение в Windows.",
  "Se grabó casi sin sonido: sube el micrófono en los ajustes de sonido de Windows.":
    "Запись почти без звука: увеличьте громкость микрофона в параметрах звука Windows.",
  "El código y los fallos": "Код и ошибки",
  "Ayuda igual que un café y es gratis: una estrella hace que lo encuentre más gente, y un fallo contado con lo que estabas haciendo es lo que hace que se arregle.":
    "Помогает не меньше кофе и ничего не стоит: благодаря звезде winshotx находит больше людей, а сообщение об ошибке с описанием ваших действий помогает её исправить.",
  "El código": "Исходный код",
  "abierto, con licencia MIT": "открытый, лицензия MIT",
  "Contar un fallo": "Сообщить об ошибке",
  // El editor: la línea de tiempo, encuadrar y el panel de guardar
  "Principio: arrástralo para recortar (tecla I)": "Начало: перетащите, чтобы обрезать (клавиша I)",
  "Final: arrástralo para recortar (tecla O)": "Конец: перетащите, чтобы обрезать (клавиша O)",
  "Arrastra los bordes azules para recortar": "Тяните синие края, чтобы обрезать",
  "Te quedas con {trozo} de {total}": "Останется {trozo} из {total}",
  "Usar el vídeo entero": "Взять видео целиком",
  Encuadrar: "Кадрировать",
  "Copiar texto": "Копировать текст",
  "Tapar datos": "Скрыть данные",
  "Vídeo con sonido. Se abre en cualquier sitio.": "Видео со звуком. Открывается везде.",
  "Se repite solo y sin sonido. Para pegarlo en un chat.": "Повторяется само, без звука. Чтобы вставить в чат.",
  "Solo el fotograma que estás viendo, sin perder nada.": "Только кадр, который вы видите, без потерь.",
  "Solo el fotograma que estás viendo, mucho más ligero.": "Только кадр, который вы видите, намного легче.",
  Sonido: "Звук",
  Tamaño: "Размер",
  "La imagen tal cual, sin perder nada.": "Изображение как есть, без потерь.",
  "La misma imagen, mucho más ligera.": "То же изображение, намного легче.",
  // El desplegable «Estudio» del editor
  Estudio: "Студия",
  Fondo: "Фон",
  "Sin fondo": "Без фона",
  Noche: "Ночь",
  Océano: "Океан",
  Coral: "Коралл",
  "Esquinas redondeadas": "Скругление углов",
  rectas: "прямые",
  // S39 (el editor de la 0.5): los grupos del panel y la barra de arriba
  "Clics y teclas": "Щелчки и клавиши",
  Cámara: "Камера",
  "Limitar a {n} MB": "Ограничить до {n} МБ",
  "Ajusta la calidad y la resolución si hace falta.": "При необходимости меняет качество и разрешение.",
  "Tamaño máximo del archivo": "Максимальный размер файла",
  "Comprimiendo de nuevo para ajustar el tamaño…": "Повторное сжатие до нужного размера…",
  "El vídeo no cabe en el límite. Recorta el vídeo o aumenta el límite de tamaño.": "Видео слишком большое. Обрежьте его или увеличьте ограничение размера файла.",
  "Calidad y tamaño": "Качество и размер",
  Estilos: "Стили",
  "Con sonido": "Со звуком",
  Color: "Цвет",
  "Tapar con mosaico": "Закрыть мозаикой",
  "Mayús+Supr": "Shift+Del",
  // S25 (marco): la captura dentro de una ventana o de un portátil
  Marco: "Рамка",
  "Marco:": "Рамка:",
  Ninguno: "Нет",
  Ventana: "Окно",
  Portátil: "Ноутбук",
  Puntero: "Указатель",
  "Movimiento suave": "Плавное движение",
  "Esconderlo cuando no se mueve": "Скрывать, когда не движется",
  "se va tras un segundo y medio quieto": "исчезает через полторы секунды покоя",
  Zoom: "Масштаб",
  "Velocidad del zoom": "Скорость приближения",
  Lenta: "Медленно",
  Normal: "Обычно",
  Rápida: "Быстро",
  Volumen: "Громкость",
  // S1 (línea de tiempo)
  "Pista de zooms": "Дорожка приближений",
  "Haz clic aquí para poner un zoom": "Щёлкните здесь, чтобы добавить приближение",
  "Zoom {n}×": "Приближение {n}×",
  "Lupa {n}×": "Лупа {n}×",
  fijo: "на месте",
  "{nombre}, de {desde} a {hasta}": "{nombre}, с {desde} до {hasta}",
  "Arrástralo para moverlo, tira de un borde para alargarlo; clic derecho o Supr para quitarlo":
    "Перетащите, чтобы переместить, тяните за край, чтобы удлинить; правый щелчок или Delete, чтобы удалить",
  "Qué hace el bloque": "Что делает блок",
  Lupa: "Лупа",
  "Forma de la lupa": "Форма лупы",
  Círculo: "Круг",
  Cuadrado: "Квадрат",
  "Rectángulo redondeado": "Скруглённый прямоугольник",
  Aumento: "Увеличение",
  "Con marco": "С рамкой",
  "Cuánto se acerca": "Насколько приближать",
  "Dónde mira": "Куда смотрит",
  "Sigue al ratón": "За мышью",
  Fijo: "На месте",
  "Entra de golpe": "Появляется сразу",
  "Quitar el zoom": "Убрать приближение",
  "Punto del zoom: arrástralo a donde tiene que mirar":
    "Точка приближения: перетащите туда, куда нужно смотреть",
  "Trozo {n} de {total}": "Часть {n} из {total}",
  "Quitar este trozo": "Убрать эту часть",
  "Volver a ponerlo": "Вернуть",
  "Velocidad del trozo": "Скорость этой части",
  "Sale de {dura}": "Получится {dura}",
  "Cortar aquí": "Разрезать здесь",
  "Corta el vídeo donde está el cabezal: después puedes quitar o acelerar cada trozo":
    "Разрезает видео в текущей позиции: потом каждую часть можно убрать или ускорить",
  "Acelerar lo escrito": "Ускорить набор текста",
  "Pone a {n}× los ratos en que escribías, sin sonido": "Моменты, когда вы печатали, идут на {n}×, без звука",
  // S2 (grabación)
  "Tecla de zoom": "Клавиша приближения",
  "Mientras grabas, púlsala y la cámara se acercará a donde tengas el ratón en ese momento. Sale como un zoom en la línea de tiempo del editor, que luego puedes mover o quitar. La pulsación también le llega al programa que estás grabando: por eso viene una que casi ninguno usa.":
    "Нажмите во время записи, и картинка приблизится туда, где сейчас мышь. На шкале времени редактора появится приближение, которое потом можно передвинуть или убрать. Нажатие доходит и до программы, которую вы записываете, поэтому выбрана клавиша, которой почти никто не пользуется.",
  "En Wayland un programa no puede leer el teclado mientras lo usa otro, así que esta tecla no hace nada mientras grabas. Los zooms se ponen después, haciendo clic en la línea de tiempo del editor.":
    "В Wayland программа не может читать клавиатуру, пока ею пользуется другая, поэтому во время записи эта клавиша ничего не делает. Приближения добавляются потом, щелчком по шкале времени в редакторе.",
  "en Wayland no funciona: los zooms se ponen en el editor":
    "в Wayland не работает: приближения добавляются в редакторе",
  "es la de grabar: al pulsarla pararías la grabación": "это клавиша записи: нажатие остановит запись",
  "es la de capturar: al pulsarla abrirías una captura": "это клавиша снимка: нажатие начнёт съёмку",
  "es la de los últimos segundos": "это клавиша последних секунд",
  "es la de capturar y editar": "это клавиша снимка с редактором",
  "La cámara": "Камера",
  "Grabar también la cámara": "Записывать и камеру",
  "Graba tu webcam a la vez, en su propio archivo junto al vídeo, para ponerla después en una esquina desde el editor. La luz de la cámara se enciende solo mientras grabas. Si otro programa la está usando o Windows no la deja (Privacidad, Cámara), se graba sin ella.":
    "Одновременно записывает веб-камеру в отдельный файл рядом с видео, чтобы потом поместить её в угол в редакторе. Индикатор камеры горит только во время записи. Если камеру занимает другая программа или Windows её не разрешает (Конфиденциальность, Камера), запись идёт без неё.",
  "Graba tu webcam a la vez, en su propio archivo junto al vídeo, para ponerla después en una esquina desde el editor. La luz de la cámara se enciende solo mientras grabas. Si no se puede encender, se graba sin ella.":
    "Одновременно записывает веб-камеру в отдельный файл рядом с видео, чтобы потом поместить её в угол в редакторе. Индикатор камеры горит только во время записи. Если включить её не удаётся, запись идёт без неё.",
  "no hay ninguna cámara conectada": "камера не подключена",
  "Qué cámara": "Какая камера",
  "Se graba la que elijas. Si un día no está conectada, se usa la primera que haya.":
    "Записывается выбранная. Если однажды она не подключена, используется первая доступная.",
  // S3 (fondos)
  "Poner una imagen tuya de fondo": "Поставить своё изображение фоном",
  Imagen: "Картинка",
  "Poner tu fondo de escritorio": "Поставить обои рабочего стола",
  Escritorio: "Обои",
  "Poner un vídeo o un GIF tuyo de fondo, que se repite": "Поставить фоном своё видео или GIF, с повтором",
  "Vídeo o GIF": "Видео или GIF",
  "Elegir cualquier color": "Выбрать любой цвет",
  "Más colores": "Другие цвета",
  "Importando el fondo": "Загрузка фона",
  Liso: "Сплошной",
  Degradado: "Градиент",
  "Saturación y brillo": "Насыщенность и яркость",
  Tono: "Оттенок",
  "Código del color": "Код цвета",
  // S4 (capturas)
  "Flecha curva": "Изогнутая стрелка",
  Línea: "Линия",
  Elipse: "Эллипс",
  Lápiz: "Карандаш",
  Foco: "Подсветка",
  // Leer los códigos QR
  "Leer el código QR": "Прочитать QR-код",
  "No he encontrado ningún código QR en esa captura.": "На этом снимке нет QR-кода.",
  // La miniatura de la esquina
  "Arrástrala a cualquier app": "Перетащите в любую программу",
  "Suéltala en cualquier app": "Отпустите в любой программе",
  Mostrar: "Показать",
  "esa miniatura ya se ha cerrado": "эта миниатюра уже закрыта",
  "ese archivo ya no está": "этого файла уже нет",
  // Después de capturar, en los ajustes
  "Después de capturar": "После снимка",
  "Miniatura en la esquina": "Миниатюра в углу",
  "Después de copiar o guardar una foto sale abajo a la derecha. Arrástrala a un chat, a un correo o a una carpeta y llega como archivo; al pasar el ratón la copias, la guardas, la editas o la anclas. Se va sola, salvo mientras tienes el ratón encima.":
    "Появляется справа внизу, когда вы скопировали или сохранили снимок. Перетащите её в чат, письмо или папку, и она попадёт туда файлом; при наведении мыши её можно скопировать, сохранить, изменить или закрепить. Исчезает сама, если на ней нет мыши.",
  No: "Нет",
  "3 s": "3 с",
  "5 s": "5 с",
  "10 s": "10 с",
  "15 s": "15 с",
  "30 s": "30 с",
  "60 s": "60 с",
  "Hasta cerrarla": "Пока не закрою",
  "Fondo en las capturas": "Фон для снимков",
  "Cada foto que copias o guardas sale sobre un fondo, con aire alrededor, sombra y las esquinas redondeadas, lista para colgarla. Con marco, va dentro de una ventana de Windows 11 (clara u oscura, como las de winshotx) o de un portátil. Son los mismos fondos del Estudio del editor. No se pone al editar, al anclar ni al leer el texto.":
    "Каждый снимок, который вы копируете или сохраняете, ложится на фон, с отступами, тенью и скруглёнными углами, готовый к публикации. С рамкой он оказывается внутри окна Windows 11 (светлого или тёмного, как у winshotx) или ноутбука. Фоны те же, что в «Студии» редактора. Фон не добавляется при правке, закреплении и распознавании текста.",
  Poco: "Мало",
  Mucho: "Много",
  "Color del fondo": "Цвет фона",
  // El historial
  Historial: "История",
  "Qué enseñar": "Что показывать",
  Todo: "Всё",
  Fotos: "Снимки",
  Vídeos: "Видео",
  "Ver más": "Показать ещё",
  "Abrir {nombre}": "Открыть {nombre}",
  "Mostrar en la carpeta": "Показать в папке",
  "Mandar a la papelera": "Переместить в Корзину",
  "¿Borrar?": "Удалить?",
  "Enviada a la papelera": "Перемещено в Корзину",
  Hoy: "Сегодня",
  Ayer: "Вчера",
  "Todavía no has guardado nada": "Пока ничего не сохранено",
  "Todavía no hay fotos guardadas": "Пока нет сохранённых снимков",
  "Todavía no hay vídeos guardados": "Пока нет сохранённых видео",
  "Las fotos que guardes y los vídeos que exportes salen aquí, de lo más nuevo a lo más viejo.":
    "Здесь появляются сохранённые снимки и экспортированные видео, сначала новые.",
  "ese archivo no es del historial": "этого файла нет в истории",
  // S26: buscar en el historial por el texto de las fotos
  "Buscar en el texto de las fotos": "Поиск по тексту на снимках",
  "Borrar la búsqueda": "Очистить поиск",
  "El texto se lee aquí, en tu PC, y no sale de él.": "Текст распознаётся здесь, на вашем ПК, и не покидает его.",
  "Ninguna foto lleva escrito «{texto}»": "Ни на одном снимке нет «{texto}»",
  "Busca en el texto de las fotos, que se lee aquí, en tu PC, y no sale de él.":
    "Ищет по тексту на снимках: он распознаётся здесь, на вашем ПК, и не покидает его.",
  "Queda 1 foto por leer: si lo lleva, saldrá aquí.":
    "Осталось распознать 1 снимок: если текст есть на нём, он появится здесь.",
  "Quedan {n} fotos por leer: las que lo lleven irán saliendo.":
    "Осталось распознать снимков: {n}. Подходящие будут появляться здесь.",
  // S5 (scroll)
  "Captura con scroll": "Снимок с прокруткой",
  "Captura con scroll: baja la página y la junta en una imagen · S":
    "Снимок с прокруткой: листает страницу и собирает её в одно изображение · S",
  "Recorta lo que se desplaza y winshotx lo bajará solo":
    "Выделите то, что прокручивается, и winshotx прокрутит сам",
  "Recorta lo que se desplaza y winshotx lo bajará solo. Para parar antes del final, pulsa {atajo}.":
    "Выделите то, что прокручивается, и winshotx прокрутит сам. Чтобы остановить раньше, нажмите {atajo}.",
  "Recorta lo que se desplaza y winshotx lo bajará solo. Para parar antes del final, deja de compartir la pantalla desde el escritorio.":
    "Выделите то, что прокручивается, и winshotx прокрутит сам. Чтобы остановить раньше, прекратите показ экрана в рабочем столе.",
  "Recorta lo que se desplaza y winshotx lo bajará solo. Para parar antes del final, ejecuta {orden}.":
    "Выделите то, что прокручивается, и winshotx прокрутит сам. Чтобы остановить раньше, выполните {orden}.",
  "Cuando el escritorio pregunte, permite la interacción remota: sin ella tendrás que bajarlo tú.":
    "Когда рабочий стол спросит, разрешите удалённое управление: без него прокручивать придётся вам.",
  "Bajando sola": "Прокручивается сама",
  "Desplázala tú": "Прокручивайте сами",
  "Sube un poco, me he perdido": "Вернитесь чуть выше, я сбился",
  "No baja sola: desplázala tú": "Сама не прокручивается: прокрутите вы",
  "Cosiendo…": "Склейка…",
  "Lo que mide ya la imagen": "Текущая высота изображения",
  "Parar y abrir en el editor lo que lleva": "Остановить и открыть готовое в редакторе",
  "Otra vez para tirar la captura": "Ещё раз, чтобы удалить снимок",
  "Esa zona es muy pequeña para desplazarla: recorta algo más grande.":
    "Эта область слишком мала для прокрутки: выделите побольше.",
  "Ya hay una captura con scroll en marcha.": "Снимок с прокруткой уже идёт.",
  // S7 (cursor)
  Nada: "Нет",
  "Esconderlo mientras escribes": "Скрывать, пока вы печатаете",
  "vuelve al mover el ratón": "возвращается при движении мыши",
  "Estela al moverse": "След при движении",
  "sin estela": "без следа",
  "Una onda en cada clic": "Волна при каждом щелчке",
  "Sonido de clic": "Звук щелчка",
  "se oye en el vídeo, también si no grabaste sonido": "слышен в видео, даже если вы писали без звука",
  "Volumen del clic": "Громкость щелчка",
  "Acercarse mientras escribes": "Приближать, пока вы печатаете",
  "al cursor de texto, o al ratón si no se ve": "к текстовому курсору или к мыши, если его не видно",
  // S8 (cámara en el Estudio)
  "arrástrala en la vista previa para moverla": "перетащите в предпросмотре, чтобы переместить",
  "Forma de la cámara": "Форма камеры",
  "Con borde": "С обводкой",
  "Recorte de la cámara": "Обрезка камеры",
  "Arrastra encima para recortarla": "Проведите по ней, чтобы обрезать",
  "Mover la cámara": "Переместить камеру",
  "Cambiar el tamaño de la cámara": "Изменить размер камеры",
  // S9 (presets y tapar)
  "Pista de lo tapado": "Дорожка скрытого",
  "Mosaico de {desde} a {hasta}": "Мозаика с {desde} до {hasta}",
  "Tira de un borde para alargarlo; clic derecho o Supr para quitarlo":
    "Тяните за край, чтобы удлинить; правый щелчок или Delete, чтобы удалить",
  "Tira de un borde para que tape más rato": "Тяните за край, чтобы скрывать дольше",
  "Quitar el mosaico": "Убрать мозаику",
  "Quitar todos ({n})": "Убрать все ({n})",
  "Buscando datos personales en el vídeo… {n} %": "Поиск личных данных в видео… {n} %",
  "No he encontrado datos personales en el vídeo": "В видео нет личных данных",
  "Tapado en el vídeo: {detalle}": "Скрыто в видео: {detalle}",
  correo: "эл. почта",
  tarjeta: "карта",
  "cuenta bancaria": "банковский счёт",
  "documento de identidad": "документ",
  teléfono: "телефон",
  "Sin guardar": "Не сохранён",
  "Guardar estilo como…": "Сохранить стиль как…",
  "Guarda el fondo, el puntero, los clics y el zoom con un nombre, para ponérselos a otro vídeo":
    "Сохраняет фон, указатель, щелчки и приближение под именем, чтобы применить к другому видео",
  "Nombre del estilo": "Название стиля",
  Reemplazar: "Заменить",
  "Ya hay uno con ese nombre: se cambia por lo de ahora": "Такое название уже есть: стиль будет заменён текущим",
  "Caben {n} estilos: borra alguno para guardar otro":
    "Помещается стилей: {n}. Удалите какой-нибудь, чтобы сохранить новый",
  "Ya hay otro estilo con ese nombre": "Уже есть другой стиль с таким названием",
  "Nombre nuevo de «{nombre}»": "Новое название для «{nombre}»",
  "Pulsa otra vez para borrar «{nombre}»": "Нажмите ещё раз, чтобы удалить «{nombre}»",
  "Cambiar el nombre de «{nombre}»": "Переименовать «{nombre}»",
  "Cambiar el nombre": "Переименовать",
  "Borrar «{nombre}»": "Удалить «{nombre}»",
  Borrar: "Удалить",
  "Estilos guardados": "Сохранённые стили",
  "Estilo guardado para todas las capturas": "Сохранённый стиль для всех снимков",
  "O un estilo guardado:": "Или сохранённый стиль:",
  "La Barra de juego también graba": "Xbox Game Bar тоже записывает",
  "Windows graba en segundo plano lo mismo que esto, y gastan los dos a la vez.":
    "Windows записывает то же самое в фоне, и ресурсы тратятся дважды.",
  Apagarla: "Выключить",
  "¿NVIDIA también graba?": "NVIDIA тоже записывает?",
  "Apaga su Repetición instantánea con Alt+Z": "Выключите «Мгновенный повтор» через Alt+Z",
  "La Repetición instantánea de NVIDIA graba la pantalla todo el rato para poder guardar lo último, igual que «Grabar siempre lo último». Con las dos encendidas se paga dos veces por lo mismo. winshotx no la apaga por su cuenta: los ajustes de NVIDIA no son públicos, y tocarlos a ciegas puede romperla en su próxima actualización.":
    "«Мгновенный повтор» NVIDIA всё время записывает экран, чтобы сохранить последние секунды, как и «Постоянная запись». Если включены оба, вы платите за одно и то же дважды. Сам winshotx его не выключает: настройки NVIDIA закрыты, и правка вслепую может сломать его при следующем обновлении.",
  "Ya lo tengo apagado": "Уже выключено",
  // S10 (sonidos)
  Suave: "Мягкий",
  Grave: "Низкий",
  Toque: "Стук",
  "Propio…": "Свой…",
  "Preparando el sonido…": "Подготовка звука…",
  "Sonido al empezar": "Звук в начале",
  "Una marimba corta justo antes de que empiece la grabación, para saber sin mirar que ya estás grabando. Suena y acaba antes de abrir el sonido, así que no queda dentro del vídeo.":
    "Короткая маримба прямо перед началом записи, чтобы не глядя понять, что запись пошла. Она звучит и заканчивается до включения звука, поэтому в видео не попадает.",
  // S11 (pistas)
  "Sonido del PC": "Звук компьютера",
  Redondeado: "Скруглённый",
  "Tu micrófono": "Ваш микрофон",
  // S21 (Linux)
  "Congela la pantalla en el momento de pulsarla y te deja recortar encima de esa foto quieta. En Wayland la tecla la elige el escritorio: winshotx le propone una, y la aceptas o la cambias en su ventana con «Cambiar».":
    "Замораживает экран в момент нажатия и даёт выделить область на неподвижном снимке. В Wayland клавишу назначает рабочий стол: winshotx предлагает свою, а вы соглашаетесь или меняете её в его окне кнопкой «Изменить».",
  "Congela la pantalla en el momento de pulsarla y te deja recortar encima de esa foto quieta: lo que se mueva debajo ya no te estorba. El escritorio se reserva algunas combinaciones y esas no llegan hasta aquí.":
    "Замораживает экран в момент нажатия и даёт выделить область на неподвижном снимке: то, что движется под ним, уже не мешает. Некоторые сочетания рабочий стол оставляет себе, и сюда они не доходят.",
  "la tecla la elige el escritorio": "клавишу назначает рабочий стол",
  "todavía sin tecla: pulsa «Cambiar»": "клавиши пока нет: нажмите «Изменить»",
  "Sin tecla": "Нет клавиши",
  "Arrancar al iniciar sesión": "Запускать при входе в систему",
  "winshotx se abre solo al entrar en tu sesión y se queda esperando, sin ventana. Sin esto hay que abrirlo a mano cada vez, y las teclas de captura no funcionan mientras no esté abierto.":
    "winshotx сам запускается при входе в систему и ждёт, без окна. Без этого его придётся каждый раз открывать вручную, а пока он закрыт, клавиши съёмки не работают.",
  "Claro, oscuro, o lo que diga el sistema y cambiar con él. Es solo el color de estas ventanas; lo que capturas no cambia.":
    "Светлая, тёмная или как в системе, с автоматической сменой. Это только цвет этих окон, ваши снимки не меняются.",
  "Español, inglés, chino, ruso, o el del sistema si winshotx lo habla. Cambia al momento y no hace falta reiniciar nada.":
    "Испанский, английский, китайский, русский или язык системы, если winshotx на нём говорит. Меняется сразу, перезапускать ничего не нужно.",
  "No hay ventana que dejar abierta: se llama con una tecla, hace lo suyo y desaparece.":
    "Держать окно открытым не нужно: вы вызываете его клавишей, он делает своё дело и исчезает.",
  "Estas son las dos teclas con las que se llama. En Wayland las elige el escritorio: acepta las que te propone en su ventana, o cámbialas ahí con «Cambiar».":
    "Это две клавиши для вызова. В Wayland их назначает рабочий стол: примите предложенные в его окне или измените их там кнопкой «Изменить».",
  "Esto es lo que queda configurado. Todo se cambia después en los ajustes, que se abren desde winshotx en el menú de aplicaciones.":
    "Вот что настроено. Всё можно изменить позже в настройках: они открываются через winshotx в меню приложений.",
  "se queda esperando, sin ventana": "ждёт в фоне, без окна",
  "Pulsa el atajo cuando quieras. Los ajustes se abren desde winshotx en el menú de aplicaciones.":
    "Нажмите сочетание, когда захотите. Настройки открываются через winshotx в меню приложений.",
  "Copiar la orden": "Скопировать команду",
  "En Sway, por ejemplo, van en ~/.config/sway/config:": "В Sway, например, они пишутся в ~/.config/sway/config:",
  "Congela la pantalla en el momento de pulsarla y te deja recortar encima de esa foto quieta. Este escritorio no deja que las apps pidan teclas: pon esta orden en sus atajos de teclado (en Sway, una línea bindsym en ~/.config/sway/config).":
    "Замораживает экран в момент нажатия и даёт выделить область на неподвижном снимке. Этот рабочий стол не даёт приложениям запрашивать клавиши: добавьте эту команду в его сочетания клавиш (в Sway это строка bindsym в ~/.config/sway/config).",
  "ponla en los atajos del escritorio": "добавьте в сочетания рабочего стола",
  // S44 (Linux, grabar)
  "Recortas igual que para una captura, pero en vez de una foto sale un vídeo. En Wayland no hay barra de grabar, porque no se puede dejar fuera del vídeo: esta misma tecla es la que para.":
    "Вы выделяете область так же, как для снимка, но получается видео. В Wayland нет панели записи, потому что её нельзя убрать из видео: останавливает эта же клавиша.",
  "este sistema no da el sonido por PipeWire ni por PulseAudio":
    "эта система не отдаёт звук ни через PipeWire, ни через PulseAudio",
  "para grabar el sonido falta el paquete gstreamer1.0-plugins-good":
    "для записи звука нужен пакет gstreamer1.0-plugins-good",
  "no hay ninguna salida de sonido": "нет ни одного устройства вывода звука",
  "al capturar ya suena el de GNOME": "при съёмке уже звучит звук GNOME",
  "no hay ningún micrófono conectado": "микрофон не подключён",
  "Para parar la grabación, pulsa {atajo}.": "Чтобы остановить запись, нажмите {atajo}.",
  "Para parar la grabación, pulsa {atajo} o usa el icono de winshotx en la bandeja.":
    "Чтобы остановить запись, нажмите {atajo} или используйте значок winshotx в трее.",
  "Para parar la grabación, pulsa {atajo} o deja de compartir la pantalla desde el escritorio.":
    "Чтобы остановить запись, нажмите {atajo} или прекратите показ экрана в рабочем столе.",
  "Para parar la grabación, pulsa {atajo}, usa el icono de winshotx en la bandeja o deja de compartir la pantalla desde el escritorio.":
    "Чтобы остановить запись, нажмите {atajo}, используйте значок winshotx в трее или прекратите показ экрана в рабочем столе.",
  "Para parar la grabación, usa el icono de winshotx en la bandeja.":
    "Чтобы остановить запись, используйте значок winshotx в трее.",
  "Para parar la grabación, usa el icono de winshotx en la bandeja o deja de compartir la pantalla desde el escritorio.":
    "Чтобы остановить запись, используйте значок winshotx в трее или прекратите показ экрана в рабочем столе.",
  "Para parar la grabación, deja de compartir la pantalla desde el escritorio o ejecuta {orden}.":
    "Чтобы остановить запись, прекратите показ экрана в рабочем столе или выполните {orden}.",
  "Para parar la grabación, ejecuta {orden}.": "Чтобы остановить запись, выполните {orden}.",
  "Este escritorio no deja que las apps pidan sus teclas. Ponlas tú en sus atajos de teclado, con estas dos órdenes:":
    "Этот рабочий стол не даёт приложениям запрашивать клавиши. Добавьте их в его сочетания клавиш сами, вот две команды:",
  // S43 (Linux en los ajustes de la 0.5)
  "Todo está en estos siete": "Всё находится в этих семи",
  "Las tres pantallas del primer día, otra vez: lo que hace cada tecla y qué elegir. Dura menos de un minuto y no cambia ningún ajuste.":
    "Три экрана первого запуска ещё раз: что делает каждая клавиша и что выбрать. Меньше минуты, настройки не меняются.",
  "Claro u oscuro, como el sistema": "Светлая или тёмная, как в системе",
  "Arranca al iniciar sesión": "Запускается при входе в систему",
  "No arranca sola al iniciar sesión": "Не запускается при входе в систему",
  "En el idioma del sistema": "На языке системы",
  // S45 (Linux): «Grabar siempre lo último» en Linux y en Wayland.
  "winshotx graba la pantalla todo el rato y va tirando lo viejo, así que lo que acaba de pasar sigue estando ahí aunque no le hubieras dado a grabar. Y cuesta: gasta más cuantos más fotogramas y más resolución le pidas, y cuanto más se mueva lo que hay en la pantalla. En Wayland el escritorio te pregunta qué pantalla compartes la primera vez, y mientras esté encendido enseña su aviso de que se está compartiendo la pantalla: es suyo y no se puede quitar.":
    "winshotx всё время записывает экран и отбрасывает старое, поэтому то, что только что произошло, остаётся доступным, даже если вы не нажимали запись. Это не бесплатно: чем больше кадров, выше разрешение и больше движения на экране, тем выше расход ресурсов. В Wayland рабочий стол в первый раз спрашивает, какой экран показать, и пока запись включена, выводит уведомление о показе экрана: оно принадлежит рабочему столу, и убрать его нельзя.",
  "mientras esté encendido, el escritorio avisa de que se comparte la pantalla":
    "пока включено, рабочий стол сообщает о показе экрана",
  "se apagó al arrancar: falta tu permiso para compartir la pantalla":
    "выключилось при запуске: нужно ваше разрешение на показ экрана",
  "se apagó porque se dejó de compartir la pantalla": "выключилось, потому что показ экрана прекращён",
  "se apagó porque la pantalla dejó de llegar": "выключилось, потому что изображение экрана перестало поступать",
  "La tecla que rescata. Guarda los últimos segundos y te los abre en el editor **sin dejar de grabar**, así que puedes seguir y volver a rescatar dentro de un rato. En Wayland la tecla la elige el escritorio: te la pregunta al encender esto, y la cambias en su ventana con «Cambiar».":
    "Клавиша, которая возвращает последнее. Сохраняет последние секунды и открывает их в редакторе, **не прерывая запись**, так что можно продолжать и позже сохранить ещё раз. В Wayland клавишу назначает рабочий стол: он спросит о ней при включении, а изменить её можно в его окне кнопкой «Изменить».",
  "Guarda los últimos segundos y te los abre en el editor **sin dejar de grabar**, así que puedes seguir y volver a rescatar dentro de un rato. Este escritorio no deja que las apps pidan teclas: pon esta orden en sus atajos de teclado.":
    "Сохраняет последние секунды и открывает их в редакторе, **не прерывая запись**, так что можно продолжать и позже сохранить ещё раз. Этот рабочий стол не даёт приложениям запрашивать клавиши: добавьте эту команду в его сочетания клавиш.",
  "Guardar ahora": "Сохранить сейчас",
  "Lo mismo que hace la tecla: guarda los últimos segundos y te los abre en el editor, sin dejar de grabar. Para cuando el escritorio no te ha dado tecla o no te acuerdas de cuál es. También lo hace la orden «winshotx --replay».":
    "То же, что делает клавиша: сохраняет последние секунды и открывает их в редакторе, не прерывая запись. Для случаев, когда рабочий стол не дал клавишу или вы её не помните. То же делает команда «winshotx --replay».",
  // S45 (Linux): el dibujo «Así va a salir» en Wayland, donde la tecla es la del escritorio.
  "**Todavía sin tecla**: pídela con «Cambiar»": "**Клавиши пока нет**: запросите её кнопкой «Изменить»",
  "Al encenderlo eliges la tecla que se queda con los últimos **{n} s**":
    "При включении вы выбираете клавишу, которая сохраняет последние **{n} с**",

  // S40 (la barra de abajo vuelve)
  Barra: "Панель",
  Copia: "Копия",
  Tour: "Обзор",
  "Buscando…": "Проверка…",
  "Ya tienes la última": "Уже последняя",
  Apoyar: "Донат",
  "Más pequeño": "Меньше",
  "Más grande": "Больше",
  "Arrastra para cambiar el tamaño": "Перетащите, чтобы изменить размер",
  "Color y tamaño": "Цвет и размер",
};
