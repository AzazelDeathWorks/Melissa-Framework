# Melissa Studio yerel deneme kılavuzu

Bu sürümde koyu arayüz, Melissa komut satırı uygulamasının içinde gelir. Kullanım için Node.js kurulumu gerekmez. Bir model veya sanal makine imajı paketle gelmez.

## İlk deneme

Linux x86-64 deneme arşivini açın. Çıkardığınız klasörde aşağıdaki komutları çalıştırın. İlk denemede boş bir klasör ve ayrı bir Melissa veri dizini kullanıyoruz. Önemli projelerde yazma yetkisi vermeden önce [durum raporunu](STUDIO_PROGRESS_TR.md) okuyun.

```sh
mkdir -p "$HOME/Melissa-Deneme"
if [ ! -e "$HOME/Melissa-Deneme/tarih-ornek.txt" ]; then
  printf 'Türkçe tarih filtresi\nAralık örneği\n' > "$HOME/Melissa-Deneme/tarih-ornek.txt"
fi
./melissa --home "$HOME/.melissa-studio-deneme" gui --workspace "$HOME/Melissa-Deneme"
```

Tarayıcının otomatik açılmasını istemiyorsanız `gui` sonrasına `--no-open` ekleyin. Terminalin gösterdiği oturum adresini aynı cihazda açın. Bu adres erişim bilgisi içerir. Adresi paylaşmayın veya bir dış ağa yönlendirmeyin. Çıkış düğmesi veya terminalde Ctrl+C sunucuyu durdurur.

1. **Proje dosyaları** bölümünü açın. “ARALIK” yazıp Ara düğmesine basın. Dosya adını seçin. İkinci satır vurgulanır. Bu işlem için API anahtarı ve model gerekmez.
2. **Görevler** bölümünden terminalde oluşturduğunuz kayıtları inceleyin. Etkin çalışma klasörüyle görev klasörünü karşılaştırın. Aynı veri dizinindeki diğer projelerin görevleri de listelenebilir.
3. **Ayarlar** içinden kendi yerel sunucunuzu veya sağlayıcınızı seçin. Yerel kullanımda yalnız cihazınıza bağlı adresi, sunucunun desteklediği protokolü, model adını ve gerçek sınırları girin. Model çağrısına ayrıca izin verin. Seçtiğiniz uzak sağlayıcı, sohbet ve izinli bağlamı alabilir.
4. **Plan** kipinde inceleme başlatın. Uygulama öncesinde proje yolunu, dosyaları, komutları ve görev kimliğini inceleyin. Bilinmeyen fiyat, eksik ortam veya güncelliğini yitirmiş kaynak işlemi durdurabilir. İlk yazmadan önce tüm adımları ayrı kopyada tutan akış henüz doğrulanmadı. Yazma denemelerinde yalnızca atılabilir proje kopyaları kullanın.

Aynı deneme alanına ikinci bir terminalden bir görev ekleyebilirsiniz. Görevler panelinde Yenile düğmesini kullanın.

```sh
./melissa --home "$HOME/.melissa-studio-deneme" --json task new \
  --workspace "$HOME/Melissa-Deneme" --goal "Tarih filtresini incele" \
  --profile melissa.code.implementer
```

## Model seçimi ve kayıtlar

- Normal kullanım seçtiğiniz modele bağlı kalır. Başka sağlayıcı kaydetmek sessiz geçiş için izin vermez. Hata veya kota sorunu olduğunda ayarları siz değiştirirsiniz.
- Fusion için etkin model sohbet ve planlama rolündedir. Farklı bir uygulayıcı seçip onaylayın. Çift, yeni görevler için geçerlidir. Otomatik öneri, yalnız açıkça işaretlenen ve kayıtlı anahtarı olan HTTPS sağlayıcıları arasından bir uygulayıcı önerir. Sıralama eşit miktarda girdi ve çıktı için kayıtlı ücretleri kullanır. Kalite sıralaması yapılmaz.
- Windows'ta depo anahtarı kullanıcı DPAPI korumasından yararlanır. Unix sistemlerinde anahtar yalnız sahibinin erişebildiği bir dosyada tutulur. macOS Keychain ve Linux Secret Service desteği bu sürümde tamamlanmadı. Deneme dizininizi, oturum bilgilerinizi ve anahtarlarınızı paylaşmayın.
- Proje araması yalnızca görünür UTF-8 dosyalarını kullanır. Tek sorgu 1–8 terim ve en fazla 256 bayttır. Dizin 20.000 dosya, dosya başına 8 MiB ve toplamda 32 MiB ile sınırlıdır. İlk 40 sonuç gösterilir. Arama sonucu eskiyse yeniden arayın. Açılan satır görünümü uzun satırları 1.024 karakterde keser.
- Sunucudan bağlantı kesilirse son bilinen veriler gösterilir. Yeniden bağlanınca görev kayıtları tekrar okunur. Bir işlemin durduğunu Görevler panelinden doğrulayın.

## Kaynaktan derleme

Depo kökünde Rust 1.98.0 ile çalıştırın.

```sh
cargo +1.98.0 build --locked -p melissa-cli --bin melissa
./target/debug/melissa --version
```

Terminal komutları [CLI rehberinde](CLI_TR.md), proje yürütme koşulları [ortam rehberinde](PROJECT_RUNTIME_TR.md) açıklanır.
