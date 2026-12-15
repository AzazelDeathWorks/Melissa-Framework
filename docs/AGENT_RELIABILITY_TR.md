# Ajan seçimi ve kanıt devri

Görev hazırlığı çevrimdışı, incelenebilir bir sezgiseldir; anlamsal anlama veya
başarı garantisi değildir. Tam dosya yolu önce gelir. Tekil dosya adı dar kapsam
önerir; aynı adlı birden çok dosya varsa otomatik yazma önerilmez. Dosya adı
verilmeyen istekte ayırt edici yol sözcüklerinden en fazla 16 dosya önerilebilir.
Bunlar bulunamazsa görünür kod kapsamına dönüş açık uyarıyla gösterilir.
Operatör, dosyaları çalıştırmadan önce kaynak özetine bağlı olarak onaylar.
Bağımlılık adayları sınırlı kaynak taramasıdır; tüm dillerin semantik çözümü sayılmaz.

`adaptive_plan.selection_evidence` seçimin nedenini, belirsiz adları ve riskli
yolları taşır. Modül sayımı yakalanmış en yakın paket manifestine dayanır;
klasör sayısı değildir. Deponun büyük olması tek başına küçük bir görevi büyütmez.
“Review the bug” salt okunurdur, “incele ve düzelt” onarımı seçer. Açık salt
okunur mod her zaman yazma niyetini sınırlar. Dil kuralları hâlâ sezgiseldir;
olumsuzlukları veya her doğal dil ifadesini kusursuz yorumladığı varsayılmaz.

Salt okunur tarif sırf rol sayısını artırmak için model test/analiz turları
kazanmaz. Normal yazıcı tariflerinde testçi ve son inceleyen korunur. Basit ve
orta hata görevinde debugger ayrıca implementer çağırmaz; karmaşık ve riskli
görevde bu devir korunur. Host'un son kabul testleri iki yolda da çalışır.
Proje sözleşmesinde host testçi yetkisi onayda ayrıca görünür; bu bir model turu
değildir. Çalıştırma bir aktif uzmanla seridir; paralel worktree yürütmesi eklenmez.

Yeni inceleyen adımları `melissa.review-evidence/v1` talimatı taşır. İnceleyen,
kesilmiş önceki aday kayıtlarının, testçi aday kayıtlarının ve devredilen açık
kontrol gözlemlerinin tüm sayfalarını `task_evidence_read` ile almadan aday
sunamaz. Host teslim edilen byte aralıklarını birleştirir; run, kaynak, artefakt
özeti ve boyutuna bağlı şifreli kayıtlar devam ettirmede yeniden açılır. Başka
run'ın okuması veya değişen kaynak için eski okuma yeterli olmaz. Yetkili kanıt
listesi genişlemez, özel oracle açılmaz. Eski kabul edilmiş talimatlar yeniden
planlamada korunur; tarihî görev yetkisi kendiliğinden değiştirilmez.

Bu kayıt **içeriğin modele teslim edildiğini** kanıtlar. Modelin onu doğru
anladığını kanıtlamaz. Son kaynak incelemesi ve gerçek host kontrolleri gereklidir.

Onaylı model havuzunda ölçülmüş başarı sırası eşitse inceleyene son yazıcıdan
farklı yapılandırılmış sağlayıcı/model tercih edilir. Daha yüksek ölçülmüş
başarı, yetki, kapasite, bağlam ve kalan bütçe denetimleri korunur. Lease içinde
model değişmez. `task metrics <id>` çıktısındaki `review_model_evidence`, aynı
model, farklı yapılandırılmış model veya kanıt yok durumunu gösterir. Farklı
adların aynı altyapıya yönlenmesi ve ortak model hataları hâlâ mümkündür;
model bağımsızlığı ya da doğruluk garantisi olarak sunulmaz.

`project doctor` yerel immutable image erişimini, aktarım kapasitesini ve henüz
çalıştırılmamış runtime kontrolünü ayırır. Onay sonrası mevcut worker ön kontrolü
ilk model isteğinden önce sürümleri ve açıkça onaylı offline bağımlılık adımlarını
doğrular. Ön kontrol sırasında duraklatma/iptal izlenir; sonuç kaynak/ortam ve
süreç kapanışıyla doğrulanır. Yalnız sürüm yoklaması için bağımlılık önbellekleri
kopyalanmaz. Geçmeyen ortam gerçek model başarısızlığı diye raporlanmaz.

## Ölçüm

[Harness Lab](HARNESS_LAB_TR.md) `agent_strategy` ekseni aynı kaynak, model,
özel host oracle, bütçe, süre ve ortam altında bir yazıcıyı normal seri uzman
zinciriyle eşleştirir. Kontrol ayarı `lab_variant: agent_strategy_off` yalnız
özel kabul tarifli program fixture'ları içindir; bir onaylı yazıcı gerektirir,
model havuzuna izin vermez ve korunan host QA'yı kapatmaz. Modelin yeniden
uzman eklemesi bu kontrol kolunda kapalıdır. Üretim varsayılanı değişmez.

Çevrimdışı regresyonlar kapsam, yetki, sayfalama, devam ettirme ve kontrol
eşitliğini doğrular. Ücretli görev çözümü veya rakiplere üstünlük ölçümü değildir.
Gerçek kalite, token, gecikme ve toplam host/worker RAM kazanımı için yetkili,
eşlenmiş canlı koşu gerekir; eksik ölçüm sıfır olarak doldurulmaz.
