//! UI strings (ported from `i18n.js`). To add a language: add a `Strings` value and list it in `all()`.

pub struct Strings {
    pub code: &'static str,
    pub language_name: &'static str,
    pub locale: &'static str,
    pub placeholder: &'static str,
    pub scanning: &'static str,
    pub items_ready: &'static str, // {n}
    pub copy_hint: &'static str,
    pub web_search: &'static str, // {q}
    pub cmd_quit: &'static str,
    pub cmd_rescan: &'static str,
    pub kind: [&'static str; 7], // app folder doc image audio video other
    pub group: [&'static str; 11], // top apps folders docs images audio videos other calc cmd web
    pub footer: [&'static str; 5], // open reveal quick close admin
    pub tooltip: &'static str,
    pub tray_open: &'static str,
    pub tray_rescan: &'static str,
    pub tray_autostart: &'static str,
    pub tray_language: &'static str,
    pub tray_winkey: &'static str,
    pub tray_dynbar: &'static str,
    pub tray_settings: &'static str,
    pub tray_quit: &'static str,
    pub kind_calc: &'static str,
    pub kind_web: &'static str,
    pub kind_cmd: &'static str,
}

pub static EN: Strings = Strings {
    code: "en",
    language_name: "English",
    locale: "en-US",
    placeholder: "Spotlight Search",
    scanning: "Scanning system…",
    items_ready: "{n} items ready",
    copy_hint: "Press Enter to copy",
    web_search: "Search the web for \"{q}\"",
    cmd_quit: "Quit Spotlight",
    cmd_rescan: "Rescan system",
    kind: ["Application", "Folder", "Document", "Image", "Music", "Video", "File"],
    group: ["Top Hit", "Applications", "Folders", "Documents", "Images", "Music", "Videos", "Other Files", "Calculator", "Command", "Web"],
    footer: ["Open", "Show in folder", "Quick select", "Close", "Run as admin"],
    tooltip: "Spotlight",
    tray_open: "Open",
    tray_rescan: "Rescan system",
    tray_autostart: "Launch at startup",
    tray_language: "Language",
    tray_winkey: "Open with the Windows key",
    tray_dynbar: "Integrate with Dynamic Bar",
    tray_settings: "Settings…",
    tray_quit: "Quit",
    kind_calc: "Calculation",
    kind_web: "Web",
    kind_cmd: "Command",
};

pub static TR: Strings = Strings {
    code: "tr",
    language_name: "Türkçe",
    locale: "tr-TR",
    placeholder: "Spotlight Araması",
    scanning: "Sistem taranıyor…",
    items_ready: "{n} öğe hazır",
    copy_hint: "Kopyalamak için Enter",
    web_search: "\"{q}\" için web'de ara",
    cmd_quit: "Spotlight'tan çık",
    cmd_rescan: "Sistemi yeniden tara",
    kind: ["Uygulama", "Klasör", "Belge", "Görsel", "Müzik", "Video", "Dosya"],
    group: ["En İyi Sonuç", "Uygulamalar", "Klasörler", "Belgeler", "Görseller", "Müzik", "Videolar", "Diğer Dosyalar", "Hesap Makinesi", "Komut", "Web"],
    footer: ["Aç", "Klasörde göster", "Hızlı seç", "Kapat", "Yönetici olarak aç"],
    tooltip: "Spotlight Clone",
    tray_open: "Aç",
    tray_rescan: "Sistemi yeniden tara",
    tray_autostart: "Bilgisayarla birlikte başlat",
    tray_language: "Dil",
    tray_winkey: "Windows tuşuyla aç",
    tray_dynbar: "Dynamic Bar ile entegre ol",
    tray_settings: "Ayarlar…",
    tray_quit: "Çık",
    kind_calc: "Hesap",
    kind_web: "Web",
    kind_cmd: "Komut",
};

pub fn by_code(code: &str) -> &'static Strings {
    if code == "tr" {
        &TR
    } else {
        &EN
    }
}

pub fn all() -> [&'static Strings; 2] {
    [&EN, &TR]
}

pub fn group_index(g: spotlight_core::Group) -> usize {
    use spotlight_core::Group::*;
    match g {
        Top => 0,
        Apps => 1,
        Folders => 2,
        Docs => 3,
        Images => 4,
        Audio => 5,
        Videos => 6,
        Other => 7,
    }
}

pub fn kind_index(k: spotlight_core::Kind) -> usize {
    use spotlight_core::Kind::*;
    match k {
        App => 0,
        Folder => 1,
        Doc => 2,
        Image => 3,
        Audio => 4,
        Video => 5,
        Other => 6,
    }
}

/// Texts of the settings page (served to Hub / the browser).
pub fn page(st: &Strings) -> serde_json::Value {
    if st.code == "tr" {
        serde_json::json!({
            "title": "Spotlight Ayarları", "general": "Genel", "language": "Dil",
            "autostart": "Bilgisayarla birlikte başlat", "autostartDesc": "Windows açılınca Spotlight arka planda hazır bekler.",
            "keys": "Kısayollar",
            "winToggle": "Windows tuşuyla aç",
            "winDesc": "Windows tuşuna tek başına basınca Başlat menüsü yerine Spotlight açılır (Başlat için Ctrl+Esc kullanılır). Win+E, Win+D gibi birleşik kısayollar aynen çalışır.",
            "winInactive": "Klavye kancası başlatılamadı, bu yüzden Windows tuşu hâlâ Başlat menüsünü açıyor.",
            "dbHeading": "Dynamic Bar", "dbToggle": "Dynamic Bar ile entegre ol",
            "dbDesc": "Kısayol, bu pencere yerine aramayı Dynamic Bar içinde açar. Sonuçlar yine Spotlight'tan gelir.",
            "dbFound": "Dynamic Bar çalışıyor",
            "dbMissing": "Dynamic Bar bulunamadı. Bunun yerine normal Spotlight çubuğu açılır.",
            "dbToken": "Dynamic Bar API anahtarı",
            "dbTokenHint": "İsteğe bağlı. İki uygulama çalışırken anahtar otomatik bulunur.",
        })
    } else {
        serde_json::json!({
            "title": "Spotlight Settings", "general": "General", "language": "Language",
            "autostart": "Launch at startup", "autostartDesc": "Spotlight waits in the background when Windows starts.",
            "keys": "Shortcuts",
            "winToggle": "Open with the Windows key",
            "winDesc": "Pressing the Windows key on its own opens Spotlight instead of the Start menu (Ctrl+Esc still opens Start). Combinations such as Win+E or Win+D keep working.",
            "winInactive": "The keyboard hook could not be started, so the Windows key still opens the Start menu.",
            "dbHeading": "Dynamic Bar", "dbToggle": "Integrate with Dynamic Bar",
            "dbDesc": "The hotkey opens the search inside Dynamic Bar instead of this window. Results still come from Spotlight.",
            "dbFound": "Dynamic Bar is running",
            "dbMissing": "Dynamic Bar was not found. The normal Spotlight bar opens instead.",
            "dbToken": "Dynamic Bar API key",
            "dbTokenHint": "Optional. The key is found automatically while both apps run.",
        })
    }
}
