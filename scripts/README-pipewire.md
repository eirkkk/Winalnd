# PipeWire على أندرويد: البناء والتشغيل (Winland)

هذا الملف يشرح **كيف تُبنى وتُشغَّل** حزمة الصوت/الكاميرا التي نُقلت من Portal.
القاعدة المتبعة: **لا شحن ملفات `.so` جاهزة**. كل ما يخصّنا (عميل الإخراج
AAudio وعميل الميكروفون/الكاميرا) يُبنى من المصدر في هذا المستودع، وPipeWire
نفسه يأتي من حزم المصدر (Termux / أوبنتو) لا من نسخة مرفقة.

## 1. المكوّنات

| المكوّن | من أين | أين يعمل |
| --- | --- | --- |
| `pipewire` / `wireplumber` / `pipewire-pulse` | حزم Termux (تُبنى من المصدر) | جانب أندرويد |
| `libwinland-pipewire-aaudio-sink.so` | نسخة Portal المبنية مسبقاً من `native/assets/libs/arm64-v8a/liblocaldesktop_pipewire_aaudio_sink.so` | جانب أندرويد |
| `libwinland-pipewire-capture.so` | نسخة Portal المبنية مسبقاً من `native/assets/libs/arm64-v8a/liblocaldesktop_pipewire_capture.so` | جانب أندرويد |
| `pipewire-v4l2` + `gstreamer1.0-pipewire` | `apt` داخل الضيف | داخل لينكس |
| `libspa-0.2-bluetooth` | `apt` داخل الضيف | داخل لينكس (سماعات البلوتوث) |

## 2. المتطلبات

```bash
# في Termux: رؤوس ومكتبات PipeWire + الثنائيات التنفيذية
pkg install pipewire wireplumber

# NDK (المسار الافتراضي في السكربت)
export ANDROID_NDK_HOME=$HOME/Android/Sdk/ndk/android-ndk-r29
```

## 3. البناء

```bash
cd winland-archives

# عميل الإخراج (مكبّر الصوت)
./scripts/build-pipewire-aaudio-sink.sh

# عميل الميكروفون + الكاميرا
BIN=capture ./scripts/build-pipewire-aaudio-sink.sh
```

الناتج:

```
app/src/main/jniLibs/arm64-v8a/libwinland-pipewire-aaudio-sink.so
app/src/main/jniLibs/arm64-v8a/libwinland-pipewire-capture.so
```

ثم حزمة التطبيق كالمعتاد:

```bash
./build-arm64.sh          # نسخة مكتبة التركيب إذا لزم
./gradlew assembleDebug
sudo pm install -r app/build/outputs/apk/debug/app-debug.apk
```

للبناء على معمارية أخرى أو مع بادئة PipeWire مختلفة:

```bash
PIPEWIRE_PREFIX=/path/to/sysroot API=31 ABI=arm64-v8a \
  ./scripts/build-pipewire-aaudio-sink.sh
```

## 4. التشغيل (تلقائي من التطبيق)

`WinlandService` ينشئ `PipeWireAudioBridge` ويشغّل
`assets/pipewire/winland-pipewire-run.sh start` عندما يجد عميل AAudio في
`nativeLibraryDir`. ماذا يفعل السكربت:

1. يجهّز `SPA_PLUGIN_DIR` (دليل فرعي لكل مصنع: `support/`, `audioconvert/`,
   `audiomixer/`) في `filesDir/pipewire/spa-0.2`.
2. يكتب إعدادات `pipewire` و`pipewire-pulse` و`client.conf` في
   `filesDir/pipewire/config`.
3. يشغّل: `pipewire` ← `wireplumber` ← `pipewire-pulse` ←
   `libwinland-pipewire-aaudio-sink.so` ← `libwinland-pipewire-capture.so`
   (وضعان: `--mic` و`--camera`).
4. يكتب علامة `/etc/winland-audio` = `pipewire` داخل جذر الضيف.

المقابس المشتركة (يرى الضيف `‎<rootfs>/tmp‎` على أنها `/tmp`):

```
‎<rootfs>/tmp/pipewire-0‎      ← بروتوكول PipeWire
‎<rootfs>/tmp/pulse/native‎    ← بروتوكول PulseAudio (PULSE_SERVER)
```

لذلك سكربت جلسة الضيف (`ProotScriptBuilder` / `ChrootScriptBuilder`) يقرأ
العلامة ويضبط:

```sh
PULSE_SERVER=unix:/tmp/pulse/native
```

ويتخطى تشغيل `pulseaudio` داخل الضيف (وإلا سرق الجهاز الافتراضي).

## 5. التحقق داخل لينكس

```bash
cat /etc/winland-audio          # يجب أن يكون: pipewire
pactl info                      # Server Name: PulseAudio (on PipeWire ...)
pactl list short sinks          # winland-audio-output
pactl list short sources        # Portal Microphone (من عميل capture)
. /usr/local/bin/winland-camera-env && cheese   # كاميرا عبر /dev/videoN
```

سجل التشغيل على جانب أندرويد:

```
/data/data/com.winland.server/files/pipewire/pipewire.log
```

## 6. الرجوع إلى جسر Oboe القديم

```bash
sudo rm /data/data/com.winland.server/files/rootfs_debian/etc/winland-audio
sudo rm /data/data/com.winland.server/app_nativeLibs/libwinland-pipewire-*.so
```

(المسار الفعلي لمكتبات التطبيق يُقرأ من `applicationInfo.nativeLibraryDir`، وهو
عادةً `/data/app/.../lib/arm64`؛ حذف العلامة وحده يكفي للرجوع إلى Oboe.)

بدون عميل AAudio يعيد `PipeWireAudioBridge.start()` القيمة `false`
ويستمر `NativeBridge.initAudioBridge()` (Oboe + FIFO) كما هو، فلا يتعطل شيء.

## 7. ملاحظة مهمة عن ثنائيات PipeWire نفسها

التطبيق (`com.winland.server`) لا يستطيع قراءة مجلد Termux (صلاحيات أندرويد
تفصل بين التطبيقات). لذلك `winland-pipewire-run.sh` يبحث عن الثنائيات في:

1. `nativeLibraryDir` (إن نُسخت إليه)،
2. `WINLAND_PREFIX/bin` (افتراضيًا `/data/data/com.termux/files/usr/bin`).

إن أردت أن يعمل الصوت دون تدخل، انسخ الثنائيات والمكتبات مرة واحدة بصلاحية
روت إلى مساحة التطبيق:

```bash
sudo mkdir -p /data/data/com.winland.server/files/pipewire/bin
sudo cp /data/data/com.termux/files/usr/bin/{pipewire,pipewire-pulse,wireplumber} \
        /data/data/com.winland.server/files/pipewire/bin/
sudo chmod 755 /data/data/com.winland.server/files/pipewire/bin/*
```

(اختياري) مرّر `WINLAND_BIN` إلى ذلك المجلد من `PipeWireAudioBridge` إذا غيّرت
الموقع.
