import { type Locale, locale } from "#lib/i18n/index.svelte.ts";

interface Labels {
  create: string;
  edit: string;
  hue: string;
  speed: string;
  mirror: string;
  paused: string;
  restore: string;
}

const labels: Record<Locale, Labels> = {
  ru: {
    create: "Создать свой фон",
    edit: "Изменить фон",
    hue: "Оттенок",
    speed: "Скорость",
    mirror: "Отразить по горизонтали",
    paused: "Анимации выключены",
    restore: "Лаунчер, сборки и стили, где выбран этот фон, вернутся к исходной сцене.",
  },
  en: {
    create: "Create a background",
    edit: "Edit background",
    hue: "Hue",
    speed: "Speed",
    mirror: "Flip horizontally",
    paused: "Animations are off",
    restore:
      "The original scene will replace this background in the launcher, instances and styles that use it.",
  },
  uk: {
    create: "Створити власне тло",
    edit: "Змінити тло",
    hue: "Відтінок",
    speed: "Швидкість",
    mirror: "Віддзеркалити по горизонталі",
    paused: "Анімації вимкнено",
    restore: "Лаунчер, збірки та стилі, де вибрано це тло, повернуться до початкової сцени.",
  },
  de: {
    create: "Hintergrund erstellen",
    edit: "Hintergrund bearbeiten",
    hue: "Farbton",
    speed: "Tempo",
    mirror: "Horizontal spiegeln",
    paused: "Animationen sind aus",
    restore:
      "Der Launcher sowie Instanzen und Stile mit diesem Hintergrund verwenden wieder die ursprüngliche Szene.",
  },
  es: {
    create: "Crear un fondo",
    edit: "Editar fondo",
    hue: "Tono",
    speed: "Velocidad",
    mirror: "Voltear horizontalmente",
    paused: "Animaciones desactivadas",
    restore:
      "El lanzador, las instancias y los estilos que usen este fondo volverán a la escena original.",
  },
  "pt-BR": {
    create: "Criar um fundo",
    edit: "Editar fundo",
    hue: "Matiz",
    speed: "Velocidade",
    mirror: "Inverter na horizontal",
    paused: "Animações desativadas",
    restore: "O launcher, as instâncias e os estilos que usam este fundo voltarão à cena original.",
  },
  pl: {
    create: "Utwórz własne tło",
    edit: "Edytuj tło",
    hue: "Odcień",
    speed: "Prędkość",
    mirror: "Odbij w poziomie",
    paused: "Animacje wyłączone",
    restore: "Launcher, instancje i style z tym tłem wrócą do oryginalnej sceny.",
  },
  tr: {
    create: "Arka plan oluştur",
    edit: "Arka planı düzenle",
    hue: "Renk tonu",
    speed: "Hız",
    mirror: "Yatay çevir",
    paused: "Animasyonlar kapalı",
    restore: "Başlatıcı ve bu arka planı kullanan örnekler ile stiller orijinal sahneye dönecek.",
  },
  "zh-CN": {
    create: "创建自定义背景",
    edit: "编辑背景",
    hue: "色调",
    speed: "速度",
    mirror: "水平翻转",
    paused: "动画已关闭",
    restore: "启动器以及使用此背景的实例和样式都将恢复为原始场景。",
  },
};

export function designLabels() {
  return labels[locale()];
}
