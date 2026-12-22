# Windows için Spotlight

Windows 11 için macOS Spotlight tarzı bir başlatıcı, Rust ile yazıldı. Bir tuşa bas, yaz; uygulama, dosya ve klasör aç, hızlı hesap yap ya da web'de ara.

[English README](README.md)

2.0 sürümü Electron uygulamasının (1.x, [`v1`](../../tree/v1) dalı) yeniden yazımıdır. Görünüm ve sonuçlar aynı, bellek kullanımı çok daha az:

| | 1.x (Electron) | 2.0 (Rust) |
|---|---|---|
| Gizliyken bellek (Görev Yöneticisi) | ~276 MB (3 süreç) | ~1 MB (özel bellek yaklaşık 11 MB) |
| Açıkken bellek | ~280 MB | ~35-50 MB |
| Boşta işlemci | küçük ama hiç sıfır değil | 0 |
| İndirme boyutu | ~100 MB | ~4 MB |

## Özellikler

- **Spotlight görünümü:** çerçevesiz arama çubuğu, Windows 11'de akrilik bulanıklık, sistemi izleyen açık/koyu tema, yuvarlak köşeler, kısa solma animasyonu.
- **Hızlı bulanık arama:** aksan ve büyük/küçük harf fark etmez, gruplu sonuçlar (En İyi Sonuç, Uygulamalar, Klasörler, Belgeler, ...), gerçek dosya simgeleri, açtıkça öğrenen sıralama. 100 000 öğede arama yaklaşık 2 ms.
- **İndekslenenler:** Başlat menüsündeki her uygulama (klasik ve Microsoft Store), oyun başlatıcıları dahil masaüstü kısayolları, Masaüstü, Belgeler, İndirilenler, Resimler, Müzik ve Videolar klasörlerindeki dosyalar.
- **Hesap makinesi:** `12*8+4` yaz, Enter ile sonucu kopyala.
- **Komutlar:** `quit` ve `rescan`.
- **Tuşlar:** Alt+Space (kullanımdaysa Ctrl+Space), isteğe bağlı olarak tek başına Windows tuşu (Win+E, Win+D gibi birleşik kısayollar çalışmaya devam eder), Yukarı/Aşağı, Enter, Ctrl+Enter ya da Ctrl+O (klasörde göster), Ctrl+Shift+Enter (yönetici olarak aç), Alt+1-9, Esc.
- **Dynamic Bar entegrasyonu:** kısayol aramayı Dynamic Bar içinde açabilir, Dynamic Bar bu uygulamanın indeksini ve sonuçlarını kullanır ([Yerel API](#yerel-api)).
- **Sentinel Hub:** ayar sayfası Sentinel Hub'da görünür, Hub'ın Spotlight görünümü aramayı bu uygulamadan yapar.
- **Diller:** English ve Türkçe, tepsi menüsünden ya da ayar sayfasından.

## Kurulum

[Son sürümden](../../releases/latest) `Spotlight-<sürüm>-setup.exe` dosyasını indirip çalıştır (yönetici izni gerekmez) ya da Sentinel Hub'dan kur.

2.0'ın ilk açılışı 1.x'in ayarlarını ve kullanım sayılarını (`%APPDATA%\spotlight-clone`) alır. Ayarlar ve indeks `%APPDATA%\Spotlight` içinde durur.

Önce 1.x'i kaldır: iki sürüm de Alt+Space'i ve Windows tuşunu kullanmak ister.

## Ayarlar

Tepsi menüsü: Aç, Ayarlar, Yeniden tara, Bilgisayarla birlikte başlat, Windows tuşuyla aç, Dynamic Bar ile entegre ol, Dil, Çık. "Ayarlar" tarayıcıda (Sentinel Hub kuruluysa onun içinde) küçük bir sayfa açar: dil, bilgisayarla birlikte başlat, Windows tuşu, Dynamic Bar entegrasyonu ve API anahtarı.

## Derleme

Rust (stable) ve MSVC derleme araçları (C++ iş yükü ve Windows SDK ile Visual Studio Build Tools).

```bat
cargo build --release -p spotlight
cargo test
```

Pencere özellikle Slint'in yazılım çizicisini kullanır: OpenGL çizici ekran kartı sürücüsünü yükler ve 100 MB'tan fazla bellek harcar. Arayüzün tamamı `crates/app/ui/main.slint` içindedir.

Kurucu (NSIS 3):

```bat
makensis -DVERSION=2.0.0 "-DSOURCE_EXE=..\target\release\spotlight.exe" installer\spotlight.nsi
```

Kurucu, Sentinel Hub'ın dayandığı sözleşmeyi korur: `setup.exe /S /D=<klasör>` sessiz kurar, `"Uninstall Spotlight.exe" /S _?=<klasör>` kaldırır.

Düzen:

- `crates/core`: indeks ve arama (ad temizleme, puanlama, hesap makinesi, tarama, kayıtlı indeks). Pencere ve arayüz kütüphanesi içermez.
- `crates/app`: pencere, tepsi, kısayollar, simgeler, yerel API, ayar sayfası.
- `tools/sp-tool`: komut satırından tara / ara / ölç.
- `tools/js-fixture`: 1.x'in JavaScript işlevlerini (`v1` dalı, `main.js`) çalıştırıp `crates/core/tests/js_compat.rs` testinin Rust çekirdeğini karşılaştırdığı beklenen sonuçları üretir.

Geliştirme ortam değişkenleri: `SP_DATA` (veri klasörü), `SP_MULTI=1` (birkaç kopya yan yana), `SP_SHOW=1` ve `SP_QUERY=metin` (hemen bir sorguyla açılır).

## Yerel API

"Dynamic Bar ile entegre ol" açıkken uygulama `127.0.0.1` üzerinde (rastgele bir port) dinler ve `%USERPROFILE%\.dynbar-ecosystem\spotlight.json` dosyasını yazar (`app`, `port`, `token`, `pid`). Her istekte `Authorization: Bearer <token>`, `127.0.0.1` ya da `localhost` bir `Host` ve `Origin` başlığının olmaması gerekir.

- `GET /status`: sürüm, öğe sayısı, tarama sürüyor mu, arayüz metinleri.
- `GET /search?q=...`: numaralı en fazla 40 sonuç.
- `GET /icon?id=...`: sonucun simgesi, PNG data URL olarak.
- `POST /open` gövde `{ "id": n, "mode": "open" | "reveal" }`: yalnızca `/search`'ün verdiği numara kabul edilir, hiçbir zaman bir yol değil.

## Lisans

MIT
