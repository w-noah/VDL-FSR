    (function () {
      var boot = {
        "en": ["Starting launcher", "Loading launcher configuration", "Initializing runtime environment", "Preparing workspace and interface"],
        "ar": ["جارٍ تشغيل المشغّل", "جارٍ تحميل إعدادات المشغّل", "جارٍ تهيئة بيئة التشغيل", "جارٍ تجهيز مساحة العمل والواجهة"],
        "de": ["Launcher wird gestartet", "Launcher-Konfiguration wird geladen", "Laufzeitumgebung wird initialisiert", "Arbeitsbereich und Oberfläche werden vorbereitet"],
        "es": ["Iniciando el launcher", "Cargando la configuración del launcher", "Inicializando el entorno de ejecución", "Preparando el espacio de trabajo y la interfaz"],
        "fr": ["Démarrage du lanceur", "Chargement de la configuration du lanceur", "Initialisation de l'environnement d'exécution", "Préparation de l'espace de travail et de l'interface"],
        "it": ["Avvio del launcher", "Caricamento della configurazione del launcher", "Inizializzazione dell'ambiente di runtime", "Preparazione di area di lavoro e interfaccia"],
        "ko": ["런처 시작 중", "런처 설정 불러오는 중", "런타임 환경 초기화 중", "작업 공간 및 인터페이스 준비 중"],
        "pl": ["Uruchamianie launchera", "Wczytywanie konfiguracji launchera", "Inicjowanie środowiska uruchomieniowego", "Przygotowywanie obszaru roboczego i interfejsu"],
        "pt-BR": ["Iniciando o launcher", "Carregando a configuração do launcher", "Inicializando o ambiente de execução", "Preparando o espaço de trabalho e a interface"],
        "ru": ["Запуск лаунчера", "Загрузка конфигурации лаунчера", "Инициализация среды выполнения", "Подготовка рабочей области и интерфейса"],
        "tr": ["Başlatıcı başlatılıyor", "Başlatıcı yapılandırması yükleniyor", "Çalışma zamanı ortamı başlatılıyor", "Çalışma alanı ve arayüz hazırlanıyor"],
        "zh-CN": ["正在启动启动器", "加载启动器配置", "初始化运行环境", "准备工作区与界面"],
        "zh-TW": ["正在啟動啟動器", "載入啟動器設定", "初始化執行環境", "準備工作區與介面"]
      };
      var lang = null;
      try { lang = localStorage.getItem("vdl.boot.lang"); } catch (e) {}
      if (!lang || !boot[lang]) {
        lang = null;
        var tags = navigator.languages && navigator.languages.length ? navigator.languages : [navigator.language || "en"];
        for (var i = 0; i < tags.length; i++) {
          try {
            var loc = new Intl.Locale(String(tags[i]).replace(/_/g, "-"));
            var code = loc.language;
            if (code === "zh") { lang = loc.maximize().script === "Hant" ? "zh-TW" : "zh-CN"; break; }
            if (code === "pt") { lang = "pt-BR"; break; }
            if (boot[code]) { lang = code; break; }
          } catch (e) {}
        }
      }
      lang = lang || "en";
      var text = boot[lang] || boot.en;
      var title = document.querySelector("[data-boot-title]");
      if (title) title.textContent = text[0];
      document.querySelectorAll("[data-boot-label]").forEach(function (el, index) {
        if (text[index + 1]) el.textContent = text[index + 1];
      });
      document.documentElement.lang = lang;
      document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
    })();
