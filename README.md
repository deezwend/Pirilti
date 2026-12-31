# Pırıltı

Windows 10/11 için tek soruluk, klavye ile kullanılan AI penceresi. Arayüz React ve TypeScript, Windows katmanı Tauri 2 ve Rust ile yazıldı.

## Başlatma

Pirilti.exe dosyasını çalıştır. Pencereyi kapatsan bile uygulama bildirim alanında açık kalır. Tamamen kapatmak için yıldız simgesine sağ tıkla ve **Çıkış** seç. Windows ile otomatik başlatma isteğe bağlıdır. WebView2 Runtime ve oturum açılmış en az bir desteklenen komut satırı aracı gerekir.

| İşlem | Kısayol |
| --- | --- |
| Göster veya kapat | Alt + Q |
| Soruyu gönder | Enter |
| Yeni satır | Shift + Enter |
| Görsel veya video yapıştır (Codex) | Ctrl + V |
| Yanıttan sonra temizle | Ctrl + Enter |
| Menüyü kapat veya soruyu silip gizle | Esc |

Kısayol başka bir uygulamadaysa ilk uygun kombinasyon seçilir. Ayarlar bölümünde Kısayol düğmesine tıkla ve yeni tuşlara bas. Ctrl, Alt veya Win ile bir tuşu birlikte kullanabilir, Shift ekleyebilir ya da tek başına bir işlev tuşu seçebilirsin. Esc kaydı iptal eder. Pırıltı görünürken başka bir uygulama odakta olsa bile kısayol pencereyi kapatır. Tekrar bastığında pencere açılır. Üst kenardan tutarak pencereyi taşıyabilirsin. Sistem tepsisindeki simgeye tıklayarak da açabilirsin.

## Dil

İlk açılışta Windows görüntüleme dili kullanılır. Desteklenmeyen dillerde arayüz İngilizce açılır. **Ayarlar → Dil** menüsünden dilini değiştirebilir veya **Sistem** ile Windows diline dönebilirsin. Tercihin cihazda saklanır. Pırıltı her başlangıçta sistem dilini yeniden kontrol eder.

Türkçe, İngilizce, Almanca, Fransızca, İspanyolca, Portekizce, İtalyanca, Lehçe, Ukraynaca, Arapça, Japonca, Korece ve Çince (basitleştirilmiş ve geleneksel) desteklenir. Yanıt dili varsayılan olarak sorunun dilidir. Yalnızca görsel gönderirsen uygulama seçili dilde açıklama ister.

## Görünüm

Sağ üstteki ayarlar düğmesinden Koyu, Açık veya Sistem seçeneğini seçebilirsin. Sistem seçiliyken pencere Windows’un uygulama temasını takip eder.

Saydamlık kapalıyken pencere tamamen opaktır. Açtığında çubukla %10–75 arasında bir değer seçebilirsin. İlk değer %42’dir. Saydamlığı kapatıp açtığında son seçtiğin değer geri gelir.

ChatGPT (Codex), Gemini (Antigravity) ve Claude (Claude Code) simgeleri yerel olarak paketlenen [Lobe Icons](https://github.com/lobehub/lobe-icons) koleksiyonundan gelir. Marka hakları ilgili sahiplerine aittir.

## Model ve düşünme düzeyi

Kurulu hizmetlerin model listeleri açılışta arka planda yenilenir. Son başarılı liste cihazda saklanır. Menü tekrar açıldığında liste beş dakikadan eskiyse yenilenir.

Modelin yanındaki beyin simgesinden düşünme düzeyini seçebilirsin. Otomatik seçeneği hizmetin kendi ayarını kullanır. Gemini’de aynı modelin farklı düzeyleri tek satırda toplanır. İlk seçimde varsa Orta kullanılır. Düzeyi değiştirdiğinde uygulama ilgili Antigravity model kimliğini seçer. Daha önce seçtiğin düzey her model için ayrı hatırlanır.

## Sağlayıcılar

- Codex için güncel Codex CLI ve kayıtlı oturum gerekir. Varsayılan model CLI tarafından seçilir. Model listesi yerel Codex önbelleğinden okunur. Kullanıcı yapılandırması, kabuk ve kancalar devre dışı bırakılır. Salt okunur ve geçici oturum açılır. Son mesaj tamamlandığında görünür.
- Antigravity için agy.exe ve açık oturum gerekir. Model menüsü agy models çıktısını kullanır. Yanıt parçalar halinde gösterilir. Araç izinleri strict seçilir.
- Claude Code için yerel claude.exe ve oturum gerekir. Araçlar devre dışı bırakılarak tek seferlik print modu kullanılır.
- Model menüsüne elle geçerli bir model kimliği de yazabilirsin. Erişimin ve kullanım ücretlerin seçtiğin hizmete bağlıdır.

Soru, ek ve yanıt geçmişini Pırıltı kaydetmez. Tercihler cihazda kalır. Her istek yeni bir geçici dizinde başlar. Ekler yalnızca Codex ile kabul edilir: PNG veya JPEG görseller en fazla 8 MB, videolar en fazla 100 MB olabilir. Gönderdiğin içerik ilgili sağlayıcının hizmetine gider. CLI ve hizmet kendi kayıtlarını tutabilir. İptal, sunucuya ulaşmış bir isteğin ücretini geri almaz. Araç sınırlamaları tam bir güvenlik yalıtımı sağlamaz.

## Görsel ve video

Görsel ve video ekleri yalnızca ChatGPT (Codex) seçiliyken kullanılabilir. Görsel için PNG veya JPEG dosyası seçebilir ya da Ctrl + V ile yapıştırabilirsin; dosya en fazla 8 MB olabilir. Video için MP4, WebM veya MOV dosyası seçebilirsin; dosya en fazla 100 MB olabilir.

Pırıltı videoyu yüklemez. Video cihazında çözülür, süresine eşit aralıklarla en fazla 6 kare çıkarılır ve bu kareler JPEG görsel olarak Codex'e gönderilir. Çok kısa videolarda daha az kare gönderilir. WebView2'nin çözemediği bir video seçilirse ekleme başarısız olur.

## Hesap, kota ve güven

Pırıltı bağımsız bir uygulamadır. OpenAI, Google veya Anthropic tarafından geliştirilmemiştir ve bu şirketlerin resmî onayını taşımaz. Her kullanıcı kendi hesabıyla ilgili sağlayıcının aracında oturum açar. Kullanım seçilen hesabın kotasından düşebilir veya API ve ek kullanım ücretlerine yansıyabilir. Güncel limitler ve faturalar için sağlayıcının hesap ekranını kontrol et.

Pırıltı her CLI başlatmasından önce Windows Authenticode imzasını ve imzalayan kuruluşu denetler. Ağdan yeni sertifika iptal kayıtları indirmez. İmzasız, beklenmeyen bir kuruluş tarafından imzalanmış veya doğrulanamayan dosyaları atlar. Geçerli bir kopya bulunamazsa hizmet kullanılamaz. Bu durumda sağlayıcının resmî Windows sürümünü kur. Yayıncı denetimi dosyanın tam sürümünü, eklentilerini veya yerel yapılandırmasını doğrulamaz.

## Kalan kota

Ayarlar’daki **Kullanım limitlerini göster** seçeneği varsayılan olarak açıktır. Kapattığında kota göstergeleri gizlenir ve yeni kota sorgusu yapılmaz. Tercihin cihazda saklanır.

Bu seçenek açıkken hizmet menüsü açıldığında Pırıltı, doğrulanmış araçlardan kalan yüzdeleri ve varsa yenilenme tarihlerini alır. Tarihler cihazın yerel saatine göredir. Sonuçlar yalnızca bellekte önbelleğe alınır. Menüyü beş dakika sonra yeniden açınca veriler yenilenir. Hesap değişikliğinde eski değerler bu süre içinde görünebilir. Kota için modele soru gönderilmez.

- Codex, app-server üzerinden `account/rateLimits/read` yanıtını kullanır.
- Antigravity, `agy usage --json` çıktısını model gruplarına göre gösterir. API anahtarıyla açılan oturumlarda bu bilgi sunulmayabilir.
- Claude Code, destekleyen sürümlerde deneysel `get_usage` isteğini kullanır. `skip_behaviors` ile geçmiş taraması kapatılır. Claude Code’un yerel oturum bilgileri Pırıltı tarafından okunmaz.

Yüzde bildirmeyen hesaplarda, eski sürümlerde ve bağlantı hatalarında tahmin gösterilmez. Kota, kalan soru sayısı değildir. Güncel değerler için sağlayıcının kullanım ekranına bakabilirsin.

## Claude Code ile dağıtım

Dağıtımdan önce [Anthropic’in Claude Code koşullarını](https://code.claude.com/docs/en/legal-and-compliance) ve [ticari hizmet sözleşmesini](https://www.anthropic.com/legal/commercial-terms) incele. Anthropic ile farklı bir anlaşma yoksa ürün içinde Claude Code çalıştırmak için ticari koşulları kabul etmek gerekir.

- Claude Code’u değiştirmeden kullan. Yerleşik oturum açma yöntemlerini kısıtlama. Pırıltı paketi Claude Code içermez.
- Her kullanıcı kendi hesabıyla doğrudan Claude Code üzerinden giriş yapmalı. Pırıltı içinde Claude.ai oturumu açtırma, oturum bilgilerini toplama veya abonelikleri ortak kullanıma açma.
- Kullanıcı adına kullanım satın alma, yeniden satış veya istekleri ortak bir hesaptan yönlendirme. Doğrudan API entegrasyonunda desteklenen API anahtarını veya bulut sağlayıcısını kullan.
- Ürün adında ve tanıtımında Anthropic ortaklığı veya onayı izlenimi verme. Dağıtımdan önce marka ve simge kullanımını ayrıca kontrol et.

## Geliştirme

Windows'ta güncel Node.js, Rust MSVC, Visual Studio C++ Build Tools ve WebView2 ile proje kökünde çalıştır.

```powershell
npm ci
npm run dev
cargo test --release --manifest-path src-tauri/Cargo.toml
npm run build
```

Yeniden derlemeden önce açık Pırıltı örneğini sistem tepsisinden kapat. Derleme programı proje köküne Pirilti.exe olarak kopyalar. Windows yükleyicisi gerekmez.
