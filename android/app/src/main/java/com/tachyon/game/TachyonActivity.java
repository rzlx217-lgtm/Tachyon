package com.tachyon.game;

import android.app.ActivityManager;
import android.app.NativeActivity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.hardware.Sensor;
import android.hardware.SensorEvent;
import android.hardware.SensorEventListener;
import android.hardware.SensorManager;
import android.database.Cursor;
import android.net.Uri;
import android.net.wifi.WifiManager;
import android.os.Build;
import android.os.Bundle;
import android.os.VibrationEffect;
import android.provider.OpenableColumns;
import android.os.Vibrator;
import android.text.InputType;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

/**
 * The game's window. Everything runs in libtachyon.so (android_main); this
 * class only reaches what has no native API: the clipboard, links, the soft
 * keyboard and a few facts about the device. The native side calls
 * {@link #platform} and receives typed text through the native methods.
 */
public class TachyonActivity extends NativeActivity {
    static {
        // Horizon's render thread (android_main, spawned by android-activity via std::thread::spawn)
        // constructs Game and Split deep in winit's event loop and needs desktop-grade stack headroom
        // rather than Rust's 2 MiB default. Setting RUST_MIN_STACK before loading libtachyon.so
        // gives android_main a 16 MiB virtual stack (demand-paged on 64-bit arm64).
        try {
            android.system.Os.setenv("RUST_MIN_STACK", "16777216", false);
        } catch (Exception ignored) {
        }
        // Loaded here as well as by NativeActivity, so the native methods below resolve.
        System.loadLibrary("tachyon");
    }

    /** Text the soft keyboard committed. */
    static native void nativeText(String text);

    /** A key the soft keyboard pressed: 1 is backspace, 2 is enter, 3 is the back gesture. */
    static native void nativeKey(int key);

    /** The soft keyboard showed or hid, whoever asked it to. */
    static native void nativeKeyboard(boolean shown, int bottom);

    /** The phone turned by (x, y) radians since the last call: the gyroscope's look. */
    static native void nativeGyro(float x, float y);

    /**
     * The file the player picked to import, copied into the cache: its path
     * and the name it had. No path: the name is why it failed, or both are
     * null when the player backed out.
     */
    static native void nativePicked(String path, String name);

    private static final int PICK = 7;

    private TextSink sink;
    private boolean keyboardShown;
    private int keyboardBottom;
    private SensorEventListener gyroscope;
    private WifiManager.MulticastLock multicast;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        sink = new TextSink(this);
        addContentView(sink, new ViewGroup.LayoutParams(1, 1));
        if (Build.VERSION.SDK_INT >= 30) {
            // The keyboard also hides on its own arrow or a swipe, which the
            // game has to know to show it again on the next press.
            getWindow().getDecorView().setOnApplyWindowInsetsListener((view, insets) -> {
                boolean shown = insets.isVisible(WindowInsets.Type.ime());
                int bottom = shown ? insets.getInsets(WindowInsets.Type.ime()).bottom : 0;
                if (shown != keyboardShown || bottom != keyboardBottom) {
                    keyboardShown = shown;
                    keyboardBottom = bottom;
                    nativeKeyboard(shown, bottom);
                }
                return view.onApplyWindowInsets(insets);
            });
        }
        if (Build.VERSION.SDK_INT >= 33) {
            // Back is the game's, as Escape is: the activity never finishes on it.
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, () -> nativeKey(3));
        }
        immersive();
    }

    @Override
    protected void onResume() {
        super.onResume();
        multicast(true);
    }

    @Override
    protected void onPause() {
        multicast(false);
        super.onPause();
    }

    /**
     * LAN games announce themselves by multicast (224.0.2.60:4445), which
     * Android's Wi-Fi drops unless an app holds this lock: with it the
     * Multiplayer list finds them, while the app is on screen.
     */
    private void multicast(boolean on) {
        if (multicast == null) {
            WifiManager wifi = (WifiManager) getApplicationContext().getSystemService(Context.WIFI_SERVICE);
            if (wifi == null) {
                return;
            }
            multicast = wifi.createMulticastLock("Tachyon LAN games");
            multicast.setReferenceCounted(false);
        }
        try {
            if (on) {
                multicast.acquire();
            } else if (multicast.isHeld()) {
                multicast.release();
            }
        } catch (RuntimeException e) {
            // A Wi-Fi service that refuses: LAN games are then found by address only.
        }
    }

    /** The system's file picker, for a world, a pack or a mod to import. */
    private void pick() {
        Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*");
        try {
            startActivityForResult(intent, PICK);
        } catch (RuntimeException e) {
            nativePicked(null, "No file picker on this phone: " + e.getMessage());
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK) {
            return;
        }
        Uri uri = result == RESULT_OK && data != null ? data.getData() : null;
        if (uri == null) {
            nativePicked(null, null);
            return;
        }
        // A world can be hundreds of megabytes: copied off the UI thread.
        new Thread(() -> copyPicked(uri), "Tachyon import").start();
    }

    private void copyPicked(Uri uri) {
        String name = "import";
        try (Cursor cursor = getContentResolver().query(uri,
                new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst() && !cursor.isNull(0)) {
                name = cursor.getString(0);
            }
        } catch (RuntimeException e) {
            // The name only tells a jar from a zip: the content decides the rest.
        }
        java.io.File dir = new java.io.File(getCacheDir(), "import");
        java.io.File[] old = dir.listFiles();
        if (old != null) {
            for (java.io.File f : old) {
                f.delete();
            }
        }
        dir.mkdirs();
        java.io.File out = new java.io.File(dir, "picked");
        try (java.io.InputStream in = getContentResolver().openInputStream(uri);
                java.io.OutputStream o = new java.io.FileOutputStream(out)) {
            if (in == null) {
                throw new java.io.IOException("the file can't be read");
            }
            byte[] buffer = new byte[1 << 16];
            int n;
            while ((n = in.read(buffer)) > 0) {
                o.write(buffer, 0, n);
            }
        } catch (java.io.IOException | RuntimeException e) {
            out.delete();
            nativePicked(null, "Copying " + name + " failed: " + e.getMessage());
            return;
        }
        nativePicked(out.getAbsolutePath(), name);
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        nativeKey(3);
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) {
            immersive();
        }
    }

    private void immersive() {
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = getWindow().getInsetsController();
            if (controller != null) {
                controller.hide(WindowInsets.Type.systemBars());
                controller.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
            }
        } else {
            getWindow().getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                            | View.SYSTEM_UI_FLAG_FULLSCREEN
                            | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                            | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
                            | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
        }
    }

    /**
     * One entry point for the native side, so it needs a single signature.
     * Runs on the game's thread; anything that touches views is posted to the
     * UI thread.
     */
    public String platform(String op, String arg) {
        switch (op) {
            case "clipboard_get":
                return clipboard();
            case "clipboard_set":
                runOnUiThread(() -> {
                    ClipboardManager manager = getSystemService(ClipboardManager.class);
                    if (manager != null) {
                        manager.setPrimaryClip(ClipData.newPlainText("Tachyon", arg));
                    }
                });
                return null;
            case "open_url":
                runOnUiThread(() -> {
                    try {
                        startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(arg))
                                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                    } catch (RuntimeException e) {
                        Toast.makeText(this, arg, Toast.LENGTH_LONG).show();
                    }
                });
                return null;
            case "keyboard":
                runOnUiThread(() -> keyboard(arg.equals("1")));
                return null;
            case "gyroscope":
                runOnUiThread(() -> gyroscope(arg.equals("1")));
                return null;
            case "pick":
                runOnUiThread(this::pick);
                return null;
            case "toast":
                runOnUiThread(() -> Toast.makeText(this, arg, Toast.LENGTH_LONG).show());
                return null;
            case "vibrate":
                vibrate(Integer.parseInt(arg));
                return null;
            case "native_lib_dir":
                return getApplicationInfo().nativeLibraryDir;
            case "files_dir":
                return getFilesDir().getAbsolutePath();
            case "external_dir": {
                java.io.File dir = getExternalFilesDir(null);
                return dir == null ? null : dir.getAbsolutePath();
            }
            case "thermal": {
                // PowerManager.getCurrentThermalStatus: 0 none to 6 shutdown.
                android.os.PowerManager power = getSystemService(android.os.PowerManager.class);
                return power == null ? "0" : Integer.toString(power.getCurrentThermalStatus());
            }
            case "total_memory": {
                ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
                getSystemService(ActivityManager.class).getMemoryInfo(info);
                return Long.toString(info.totalMem);
            }
            case "insets":
                return insets();
            case "density":
                return Float.toString(getResources().getDisplayMetrics().density);
            case "dark":
                return (getResources().getConfiguration().uiMode
                        & android.content.res.Configuration.UI_MODE_NIGHT_MASK)
                        == android.content.res.Configuration.UI_MODE_NIGHT_YES ? "1" : "0";
            case "language":
                return java.util.Locale.getDefault().toLanguageTag();
            case "version_code":
                try {
                    return Long.toString(getPackageManager()
                            .getPackageInfo(getPackageName(), 0).getLongVersionCode());
                } catch (android.content.pm.PackageManager.NameNotFoundException e) {
                    return null;
                }
            case "intent_extra":
                return getIntent() == null ? null : getIntent().getStringExtra(arg);
            case "model":
                return Build.MANUFACTURER + " " + Build.MODEL + " (Android " + Build.VERSION.RELEASE + ")";
            default:
                return null;
        }
    }

    private String clipboard() {
        ClipboardManager manager = getSystemService(ClipboardManager.class);
        if (manager == null || !manager.hasPrimaryClip()) {
            return "";
        }
        ClipData clip = manager.getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) {
            return "";
        }
        CharSequence text = clip.getItemAt(0).coerceToText(this);
        return text == null ? "" : text.toString();
    }

    /** Turning the phone looks around, as in Zalith Launcher 2: its X axis turns, its Y axis tilts. */
    private void gyroscope(boolean on) {
        SensorManager sensors = getSystemService(SensorManager.class);
        if (sensors == null) {
            return;
        }
        if (gyroscope != null) {
            sensors.unregisterListener(gyroscope);
            gyroscope = null;
        }
        Sensor sensor = sensors.getDefaultSensor(Sensor.TYPE_GYROSCOPE);
        if (!on || sensor == null) {
            return;
        }
        gyroscope = new SensorEventListener() {
            private long last;

            @Override
            public void onSensorChanged(SensorEvent event) {
                if (last != 0) {
                    float seconds = (event.timestamp - last) / 1e9f;
                    // The other landscape turns the axes round.
                    float sign = getWindowManager().getDefaultDisplay().getRotation()
                            == android.view.Surface.ROTATION_270 ? -1f : 1f;
                    nativeGyro(sign * event.values[0] * seconds, sign * event.values[1] * seconds);
                }
                last = event.timestamp;
            }

            @Override
            public void onAccuracyChanged(Sensor sensor, int accuracy) {
            }
        };
        sensors.registerListener(gyroscope, sensor, SensorManager.SENSOR_DELAY_GAME);
    }

    private void vibrate(int millis) {
        Vibrator vibrator = getSystemService(Vibrator.class);
        if (vibrator != null && vibrator.hasVibrator()) {
            vibrator.vibrate(VibrationEffect.createOneShot(millis, VibrationEffect.DEFAULT_AMPLITUDE));
        }
    }

    /** The display cutout's margins in pixels: "left,top,right,bottom". */
    private String insets() {
        WindowInsets insets = getWindow().getDecorView().getRootWindowInsets();
        DisplayCutout cutout = insets == null ? null : insets.getDisplayCutout();
        if (cutout == null) {
            return "0,0,0,0";
        }
        return cutout.getSafeInsetLeft() + "," + cutout.getSafeInsetTop() + ","
                + cutout.getSafeInsetRight() + "," + cutout.getSafeInsetBottom();
    }

    private void keyboard(boolean show) {
        InputMethodManager manager = getSystemService(InputMethodManager.class);
        if (manager == null) {
            return;
        }
        if (show) {
            sink.setFocusableInTouchMode(true);
            sink.requestFocus();
            manager.restartInput(sink);
            // showSoftInput is ignored until the view has taken focus.
            sink.post(() -> {
                if (Build.VERSION.SDK_INT >= 30) {
                    WindowInsetsController controller = getWindow().getInsetsController();
                    if (controller != null) {
                        controller.show(WindowInsets.Type.ime());
                    }
                }
                manager.showSoftInput(sink, 0);
            });
        } else {
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController controller = getWindow().getInsetsController();
                if (controller != null) {
                    controller.hide(WindowInsets.Type.ime());
                }
            }
            manager.hideSoftInputFromWindow(sink.getWindowToken(), 0);
            sink.clearFocus();
        }
    }

    /**
     * A view the soft keyboard types into. It keeps no text: what is committed
     * goes to the game's focused field, and a word still being composed is
     * typed and erased there as it changes, so the field always shows it.
     */
    static final class TextSink extends View {
        TextSink(Context context) {
            super(context);
            setFocusable(true);
        }

        @Override
        public boolean onCheckIsTextEditor() {
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            info.inputType = InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
            info.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN
                    | EditorInfo.IME_FLAG_NO_EXTRACT_UI
                    | EditorInfo.IME_ACTION_DONE;
            return new Connection(this);
        }
    }

    static final class Connection extends BaseInputConnection {
        /** The word the keyboard is composing, as typed into the field so far. */
        private String composing = "";

        Connection(View view) {
            super(view, false);
        }

        private void replaceComposing(String text) {
            int same = 0;
            while (same < composing.length() && same < text.length()
                    && composing.charAt(same) == text.charAt(same)) {
                same++;
            }
            for (int i = composing.codePointCount(same, composing.length()); i > 0; i--) {
                nativeKey(1);
            }
            if (same < text.length()) {
                nativeText(text.substring(same));
            }
            composing = text;
        }

        @Override
        public boolean setComposingText(CharSequence text, int position) {
            replaceComposing(text.toString());
            return true;
        }

        @Override
        public boolean finishComposingText() {
            composing = "";
            return true;
        }

        @Override
        public boolean commitText(CharSequence text, int position) {
            replaceComposing(text.toString());
            composing = "";
            return true;
        }

        @Override
        public boolean deleteSurroundingText(int before, int after) {
            if (!composing.isEmpty()) {
                composing = "";
            }
            for (int i = 0; i < before; i++) {
                nativeKey(1);
            }
            return true;
        }

        @Override
        public boolean sendKeyEvent(KeyEvent event) {
            if (event.getAction() != KeyEvent.ACTION_DOWN) {
                return true;
            }
            switch (event.getKeyCode()) {
                case KeyEvent.KEYCODE_DEL:
                    composing = "";
                    nativeKey(1);
                    break;
                case KeyEvent.KEYCODE_ENTER:
                case KeyEvent.KEYCODE_NUMPAD_ENTER:
                    composing = "";
                    nativeKey(2);
                    break;
                default:
                    int c = event.getUnicodeChar();
                    if (c != 0) {
                        nativeText(new String(Character.toChars(c)));
                    }
            }
            return true;
        }

        @Override
        public boolean performEditorAction(int action) {
            composing = "";
            nativeKey(2);
            return true;
        }
    }
}
